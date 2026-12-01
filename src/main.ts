import { createApp } from 'vue';
import App from './App.vue';
import './styles/shared/tokens.css';
import './styles/shared/components.css';
import './styles/shared/navigation.css';
import './styles/shared/settings.css';
import './styles/shared/scrollbars.css';
import './styles/desktop.css';
import './track-cache.css';
import './styles/mobile.css';
import './styles/mobile-player.css';
import './styles/tv.css';
// Last: the one focus ring of the app overrides whatever came before.
import './styles/shared/focus.css';

createApp(App).mount('#app');
