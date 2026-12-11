// Мост окна к главному процессу. Окно в песочнице (sandbox: true):
// preload видит только модуль electron; N-API считается в главном процессе.
// Служебные вызовы замеров есть только при TAY4_BENCH=1 (R-2.4-7).
const { contextBridge, ipcRenderer } = require('electron');

const napiAvailable = ipcRenderer.sendSync('napi:available');
const bench = ipcRenderer.sendSync('bench:enabled');

const api = {
  napiAvailable,
  // счёт в главном процессе (N-API), точки приходят копией через IPC
  napiFreq: (flat, n, wmin, wmax) => ipcRenderer.invoke('napi:freq', flat, n, wmin, wmax),
  print: (how) => ipcRenderer.invoke('print', how),
  exportFiles: (kind, svg) => ipcRenderer.invoke('export', kind, svg),
  info: () => ipcRenderer.invoke('info'),
};
if (bench) {
  Object.assign(api, {
    report: (name, json) => ipcRenderer.invoke('report', name, json),
    sendKey: (k) => ipcRenderer.invoke('send-key', k),
    sendWheel: (w) => ipcRenderer.invoke('send-wheel', w),
    quit: () => ipcRenderer.invoke('quit'),
  });
}
contextBridge.exposeInMainWorld('tay4host', api);
