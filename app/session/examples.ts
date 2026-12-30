/**
 * Примеры моделей (FR-HLP-006), по порядку показа. Список закрытый: окно называет пример
 * именем, а файл выбирает главный процесс (`shell/examples.ts`).
 */
export const EXAMPLE_IDS = [
  'pi-oscillatory',
  'pid-delay',
  'pid-two-parameters',
  'pi-saturation',
  'relay-delay',
  'servo-load',
] as const;
export type ExampleId = (typeof EXAMPLE_IDS)[number];
