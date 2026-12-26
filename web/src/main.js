import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { loadLocale, startLanguage } from './lib/locales.js';

const start = () => mount(App, { target: document.getElementById('app') });
const texts = loadLocale(startLanguage());
// The slides wait for nothing; the other pages have their texts from the first moment.
if (/^\/(display|obs)(\/|$)/.test(location.pathname)) start();
else texts.then(start);
