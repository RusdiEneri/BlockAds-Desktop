import React from 'react';

interface BrandLogoProps {
  className?: string;
}

/*
  Desktop BlockAds mark: minimalist laptop screen with an amber ad tile,
  cyan banner strip, and a crimson stop-X badge echoing the Windows app icon.
*/
export const BrandLogo: React.FC<BrandLogoProps> = ({ className = 'h-8 w-8' }) => (
  <svg
    viewBox="0 0 64 64"
    className={className}
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient id="baTileBg" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stopColor="#1c3147" />
        <stop offset="100%" stopColor="#0d141c" />
      </linearGradient>
    </defs>
    <rect x="3" y="3" width="58" height="58" rx="13" fill="url(#baTileBg)" stroke="#48627e" strokeWidth="1.2" />
    {/* Laptop lid and screen */}
    <rect x="12" y="16" width="40" height="26" rx="2.8" fill="#e8eef5" />
    <rect x="14.2" y="18.2" width="35.6" height="21.6" rx="1.4" fill="#131c26" />
    {/* Webpage lines */}
    <rect x="17" y="29.5" width="22" height="1.8" rx="0.9" fill="#405266" />
    <rect x="17" y="32.8" width="19" height="1.8" rx="0.9" fill="#405266" />
    <rect x="17" y="36.1" width="14" height="1.8" rx="0.9" fill="#405266" />
    {/* Top banner strip */}
    <rect x="17" y="21" width="19" height="6" rx="1.2" fill="#38bdd4" />
    {/* Active protection webcam dot */}
    <circle cx="32" cy="17.1" r="0.9" fill="#2fd367" />
    {/* Laptop base deck */}
    <path d="M10.5 43H53.5L57.5 46.2H6.5L10.5 43Z" fill="#dce4ec" />
    <rect x="6.5" y="45.6" width="51" height="2.2" rx="1.1" fill="#a4b2c2" />
    <rect x="27" y="43" width="10" height="1.3" rx="0.65" fill="#708092" />
    {/* Amber ad card + crimson blocked X badge */}
    <rect x="35.5" y="23.5" width="12.5" height="14" rx="1.8" fill="#f5a623" />
    <circle cx="44.2" cy="23.4" r="11.5" fill="#101821" />
    <circle cx="44.2" cy="23.4" r="9.9" fill="#e53935" />
    <path
      d="M40.3 19.5L48.1 27.3M48.1 19.5L40.3 27.3"
      stroke="#ffffff"
      strokeWidth="2.8"
      strokeLinecap="round"
    />
  </svg>
);
