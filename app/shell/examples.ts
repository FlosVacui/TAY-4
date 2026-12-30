// Файлы примеров вшиты в программу: пропасть, испортиться или подмениться рядом с ней им негде.
import piOscillatory from '../examples/pi-oscillatory.json?raw';
import piSaturation from '../examples/pi-saturation.json?raw';
import pidDelay from '../examples/pid-delay.json?raw';
import pidTwoParameters from '../examples/pid-two-parameters.json?raw';
import relayDelay from '../examples/relay-delay.json?raw';
import servoLoad from '../examples/servo-load.json?raw';
import type { ExampleId } from '../session';

/** Текст файла каждого примера. */
export const EXAMPLE_FILES: Readonly<Record<ExampleId, string>> = {
  'pi-oscillatory': piOscillatory,
  'pid-delay': pidDelay,
  'pid-two-parameters': pidTwoParameters,
  'pi-saturation': piSaturation,
  'relay-delay': relayDelay,
  'servo-load': servoLoad,
};
