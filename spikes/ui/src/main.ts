// Точка входа интерфейса: выбрать ядро по оболочке и смонтировать окно.
import { mount } from 'svelte';
import App from './App.svelte';
import { connect } from './lib/backend';

const flags = new URLSearchParams(location.search);
const target = document.getElementById('app')!;

connect()
  .then((backend) => mount(App, { target, props: { backend, flags } }))
  .catch((e) => {
    target.textContent = `Ядро не подключилось: ${e}`;
  });
