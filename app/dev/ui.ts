import { mount } from 'svelte';
import Ui from './Ui.svelte';
import { loadCore } from './browser';

const target = document.getElementById('app') as HTMLElement;
mount(Ui, { target, props: { core: await loadCore() } });
