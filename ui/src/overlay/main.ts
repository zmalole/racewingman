import { mount } from 'svelte';
import '../shared/theme.css';
import Hud from './Hud.svelte';

export default mount(Hud, { target: document.getElementById('app')! });
