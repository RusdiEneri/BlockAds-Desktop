import React from 'react';
import { createRoot } from 'react-dom/client';
import './style.css';
import { applyTheme, loadAccent, loadThemeMode } from './lib/theme';
import App from './App';

applyTheme(loadThemeMode(), loadAccent());

const container = document.getElementById('root');
if (!container) {
  throw new Error('Root element is missing from index.html');
}

createRoot(container).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
