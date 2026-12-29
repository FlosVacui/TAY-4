// Мост окна к главному процессу. Окно в песочнице: здесь доступен только
// модуль electron, наружу отдаются десять функций.
import { contextBridge, ipcRenderer, webUtils } from 'electron';
import type { Bridge } from './bridge';
import { CHANNELS } from './bridge';

const bridge: Bridge = {
  hello: () => ipcRenderer.invoke(CHANNELS.hello),
  send: (command) => ipcRenderer.invoke(CHANNELS.command, command),
  onSnapshot: (run) => void ipcRenderer.on(CHANNELS.snapshot, (_, snapshot) => run(snapshot)),
  onCore: (run) => void ipcRenderer.on(CHANNELS.core, (_, news) => run(news)),
  onNotice: (run) => void ipcRenderer.on(CHANNELS.notice, (_, notice) => run(notice)),
  onLists: (run) => void ipcRenderer.on(CHANNELS.lists, (_, lists) => run(lists)),
  // Путь есть только у настоящего файла: собранный страницей даёт пустую строку
  drop: (files) => ipcRenderer.send(CHANNELS.drop, files.map((file) => webUtils.getPathForFile(file)).filter(Boolean)),
  onAsk: (run) => void ipcRenderer.on(CHANNELS.ask, (_, question) => run(question)),
  onMenu: (run) => void ipcRenderer.on(CHANNELS.menu, (_, id) => run(id)),
  fault: (fault) => ipcRenderer.send(CHANNELS.fault, fault),
};
contextBridge.exposeInMainWorld('tay4', bridge);

// Порт через contextBridge не проходит: он передаётся сообщением самому окну
ipcRenderer.on(CHANNELS.port, (event) => {
  window.postMessage(CHANNELS.port, window.location.origin, event.ports);
});
