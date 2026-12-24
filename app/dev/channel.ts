import type { FromCore, PortLike, ToCore } from '../contract';

interface End<Out, In> extends PortLike<Out, In> {
  deliver(message: In): void;
}

/** Пара портов на одной странице: доставка — следующей микрозадачей, как в жизни. */
export function localPorts(): [PortLike<ToCore, FromCore>, PortLike<FromCore, ToCore>] {
  let open = true;
  const make = <Out, In>(peer: () => End<In, Out>): End<Out, In> => {
    let receive: ((message: In) => void) | null = null;
    const early: In[] = [];
    const closers: (() => void)[] = [];
    const end = {
      post: (message: Out) =>
        queueMicrotask(() => {
          if (open) peer().deliver(message);
        }),
      listen(run: (message: In) => void) {
        receive = run;
        for (const message of early.splice(0)) run(message);
      },
      onClose: (run: () => void) => void closers.push(run),
      close() {
        if (!open) return;
        open = false;
        for (const run of (peer() as unknown as { closers: (() => void)[] }).closers) run();
      },
      deliver(message: In) {
        if (receive) receive(message);
        else early.push(message);
      },
      closers,
    };
    return end;
  };
  const near: End<ToCore, FromCore> = make<ToCore, FromCore>(() => far);
  const far: End<FromCore, ToCore> = make<FromCore, ToCore>(() => near);
  return [near, far];
}
