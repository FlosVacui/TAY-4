// Вход служебного процесса `tay4-core`: N-API и диспетчер. Путей к файлам
// пользователя он не получает и на диск не пишет (ADR-0003, раздел 1).
import { createRequire } from 'node:module';
import type { MessagePortMain } from 'electron';
import type { FromCore, PortLike, ToCore } from '../contract';
import type { ControlIn, ControlOut, NativeModule } from '../core-host';
import { nativeEngine, serve } from '../core-host';
import { nodeClock } from './clock';

const wrap = (port: MessagePortMain): PortLike<FromCore, ToCore> => ({
  post: (message) => port.postMessage(message),
  listen(receive) {
    port.on('message', (event) => receive(event.data as ToCore));
    port.start();
  },
  onClose: (run) => void port.on('close', run),
  close: () => port.close(),
});

const parent = process.parentPort;
const post = (message: ControlOut) => parent.postMessage(message);
const module = createRequire(import.meta.url)(process.argv[2] ?? '') as NativeModule;

serve(
  {
    post,
    listen: (receive) =>
      void parent.on('message', ({ data, ports: [port] }) => {
        receive(data as ControlIn, port && wrap(port));
      }),
  },
  nativeEngine(module, (at) => post({ t: 'panic', at })),
  nodeClock,
  // Ядро не слушает отмену: перезапустить может только главный процесс
  () => process.exit(1),
);
