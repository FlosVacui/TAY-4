import { mount } from 'svelte';
import States from './States.svelte';
import { loadCore } from './browser';
import { STATES } from './states';

const target = document.getElementById('app') as HTMLElement;
// Тест витрины обходит весь список
Object.assign(window, { STATES });
mount(States, { target, props: { core: await loadCore() } });
