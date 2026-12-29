//! UDP and TCP listeners bound to loopback.
//!
//! UDP evaluates rewrites, blocklists and cache hits inline on the receive
//! thread, then dispatches only cache-miss DoH calls to a bounded worker pool
//! so slow upstream queries never stall blocked or cached traffic. TCP uses a
//! blocking accept woken by a self-connect on shutdown to keep idle CPU at zero.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;

use crate::dns::{FastPath, Resolver, UpstreamTask};

const UDP_WORKERS: usize = 16;
const UDP_QUEUE_CAP: usize = 128;
const MAX_TCP_CONCURRENT: usize = 32;

struct UdpJob {
    peer: SocketAddr,
    task: UpstreamTask,
}

pub struct Listener {
    ip: IpAddr,
    port: u16,
    running: Arc<AtomicBool>,
    tx: Option<mpsc::SyncSender<UdpJob>>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Listener {
    /// Bind UDP and TCP on the same loopback port. Port 0 asks the OS for an
    /// ephemeral port, used by tests and when port 53 is unavailable.
    pub fn bind(resolver: Arc<Resolver>, ipv6: bool, port: u16) -> std::io::Result<Self> {
        let ip: IpAddr = if ipv6 {
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        } else {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        };

        // TCP first so the port is reserved before UDP binds to it.
        let tcp = TcpListener::bind(SocketAddr::new(ip, port))?;
        let actual_port = tcp.local_addr()?.port();
        let udp = UdpSocket::bind(SocketAddr::new(ip, actual_port))?;
        udp.set_read_timeout(Some(Duration::from_millis(400)))?;

        let running = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::sync_channel::<UdpJob>(UDP_QUEUE_CAP);
        let rx = Arc::new(Mutex::new(rx));
        let mut threads = Vec::with_capacity(UDP_WORKERS + 2);

        for _ in 0..UDP_WORKERS {
            let worker_rx = Arc::clone(&rx);
            let worker_sock = udp.try_clone()?;
            let worker_resolver = Arc::clone(&resolver);
            threads.push(thread::spawn(move || loop {
                let job = worker_rx.lock().recv();
                let Ok(job) = job else { break };
                let reply =
                    worker_resolver.finish_upstream(job.task, &job.peer.ip().to_string(), "UDP");
                if !reply.is_empty() {
                    let _ = worker_sock.send_to(&reply, job.peer);
                }
            }));
        }

        {
            let resolver = Arc::clone(&resolver);
            let running = Arc::clone(&running);
            let tx = tx.clone();
            threads.push(thread::spawn(move || udp_loop(udp, resolver, running, tx)));
        }
        {
            let resolver = Arc::clone(&resolver);
            let running = Arc::clone(&running);
            threads.push(thread::spawn(move || tcp_loop(tcp, resolver, running)));
        }

        Ok(Self {
            ip,
            port: actual_port,
            running,
            tx: Some(tx),
            threads,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn is_ipv6(&self) -> bool {
        self.ip.is_ipv6()
    }

    fn shutdown(&mut self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        // Dropping the sender closes the worker channel cleanly.
        self.tx.take();
        // Self-connect wakes the blocking TCP accept immediately.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::new(self.ip, self.port),
            Duration::from_millis(200),
        );
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }

    pub fn stop(mut self) {
        self.shutdown();
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn udp_loop(
    socket: UdpSocket,
    resolver: Arc<Resolver>,
    running: Arc<AtomicBool>,
    tx: mpsc::SyncSender<UdpJob>,
) {
    let mut buf = vec![0u8; 4096];
    while running.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buf) {
            Ok((len, peer)) => {
                let peer_ip = peer.ip().to_string();
                let (app_name, app_path) =
                    crate::app_lookup::resolve_owner(&peer_ip, peer.port(), "UDP");
                match resolver.handle_fast_with_app(
                    &buf[..len],
                    &peer_ip,
                    &app_name,
                    &app_path,
                    "UDP",
                ) {
                    FastPath::Reply(reply) => {
                        if !reply.is_empty() {
                            let _ = socket.send_to(&reply, peer);
                        }
                    }
                    FastPath::Upstream(task) => {
                        let fallback_req = task.request.clone();
                        let job = UdpJob { peer, task: *task };
                        if let Err(err) = tx.try_send(job) {
                            let servfail = crate::dns::proto::error_reply(
                                &fallback_req,
                                crate::dns::proto::rcode::SERVFAIL,
                            );
                            let _ = socket.send_to(&servfail, peer);
                            drop(err);
                        }
                    }
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

struct ActiveTcpGuard(Arc<AtomicUsize>);

impl Drop for ActiveTcpGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn tcp_loop(listener: TcpListener, resolver: Arc<Resolver>, running: Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    while running.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, peer)) => {
                if !running.load(Ordering::Acquire) {
                    break;
                }
                let current = active.fetch_add(1, Ordering::Relaxed);
                if current >= MAX_TCP_CONCURRENT {
                    active.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
                let guard = ActiveTcpGuard(Arc::clone(&active));
                let resolver = Arc::clone(&resolver);
                thread::spawn(move || {
                    let _guard = guard;
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    handle_tcp(stream, peer, resolver);
                });
            }
            Err(_) => {
                if !running.load(Ordering::Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn handle_tcp(mut stream: TcpStream, peer: SocketAddr, resolver: Arc<Resolver>) {
    let mut len_buf = [0u8; 2];
    if stream.read_exact(&mut len_buf).is_err() {
        return;
    }
    let len = u16::from_be_bytes(len_buf) as usize;
    if len == 0 || len > 4096 {
        return;
    }
    let mut body = vec![0u8; len];
    if stream.read_exact(&mut body).is_err() {
        return;
    }
    let peer_ip = peer.ip().to_string();
    let (app_name, app_path) = crate::app_lookup::resolve_owner(&peer_ip, peer.port(), "TCP");
    let reply = match resolver.handle_fast_with_app(&body, &peer_ip, &app_name, &app_path, "TCP") {
        crate::dns::FastPath::Reply(reply) => reply,
        crate::dns::FastPath::Upstream(task) => resolver.finish_upstream(*task, &peer_ip, "TCP"),
    };
    if reply.is_empty() || reply.len() > u16::MAX as usize {
        return;
    }
    let mut framed = Vec::with_capacity(reply.len() + 2);
    framed.extend_from_slice(&(reply.len() as u16).to_be_bytes());
    framed.extend_from_slice(&reply);
    let _ = stream.write_all(&framed);
    let _ = stream.flush();
}
