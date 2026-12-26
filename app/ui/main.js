let n = 0; const t0 = performance.now();
(function f() { if (++n < 120) requestAnimationFrame(f);
  else window.__TAURI__.core.invoke('painted', { info: `120 frames in ${Math.round(performance.now() - t0)} ms, ${navigator.userAgent}` }); })();
