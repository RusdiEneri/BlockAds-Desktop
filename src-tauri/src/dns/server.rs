//! UDP and TCP listeners bound to loopback.
//!
//! Two OS threads per socket family is enough for desktop DNS load and keeps
//! the proxy free of async plumbing on the answer path. Every connection is
//! isolated: a panic in one handler never takes the listener down.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::dns::Resolver;

pub struct Listener {
    port: u16,
    running: Arc<AtomicBool>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Listener {
    /// Bind UDP and TCP on the same port. Port 0 asks the OS for a free port,
    /// which is what the tests and the "engine not yet armed" state use.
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
        tcp.set_nonblocking(true)?;

        let running = Arc::new(AtomicBool::new(true));
        let mut threads = Vec::new();

        {
            let resolver = Arc::clone(&resolver);
            let running = Arc::clone(&running);
            threads.push(thread::spawn(move || udp_loop(udp, resolver, running)));
        }
        {
            let resolver = Arc::clone(&resolver);
            let running = Arc::clone(&running);
            threads.push(thread::spawn(move || tcp_loop(tcp, resolver, running)));
        }

        Ok(Self {
            port: actual_port,
            running,
            threads,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(mut self) {
        self.running.store(false, Ordering::SeqCst);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

fn udp_loop(socket: UdpSocket, resolver: Arc<Resolver>, running: Arc<AtomicBool>) {
    let mut buf = vec![0u8; 4096];
    while running.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buf) {
            Ok((len, peer)) => {
                let reply = resolver.handle(&buf[..len], &peer.ip().to_string(), "UDP");
                if !reply.is_empty() {
                    let _ = socket.send_to(&reply, peer);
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

fn tcp_loop(listener: TcpListener, resolver: Arc<Resolver>, running: Arc<AtomicBool>) {
    while running.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let resolver = Arc::clone(&resolver);
                thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    handle_tcp(stream, peer, resolver);
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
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
    let reply = resolver.handle(&body, &peer.ip().to_string(), "TCP");
    if reply.is_empty() || reply.len() > u16::MAX as usize {
        return;
    }
    let mut framed = Vec::with_capacity(reply.len() + 2);
    framed.extend_from_slice(&(reply.len() as u16).to_be_bytes());
    framed.extend_from_slice(&reply);
    let _ = stream.write_all(&framed);
    let _ = stream.flush();
}
