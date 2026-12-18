import { mount } from 'svelte';
import '../shared/theme.css';
import App from './App.svelte';

export default mount(App, { target: document.getElementById('app')! });
