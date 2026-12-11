// Мост окна предпросмотра печати.
const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('preview', {
  render: (o) => ipcRenderer.invoke('preview:render', o),
  print: (o) => ipcRenderer.invoke('preview:print', o),
  save: () => ipcRenderer.invoke('preview:save'),
});
