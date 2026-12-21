import type { User } from '@app/hooks/useUser';
import { loadLocaleData } from '@app/i18n/loadLocale';
import '@app/styles/globals.css';
import { polyfillIntl } from '@app/utils/polyfillIntl';
import '@fontsource-variable/inter';
import type { PublicSettingsResponse } from '@server/interfaces/api/settingsInterfaces';
import type { AvailableLocale } from '@server/types/languages';
import axios from 'axios';
import { createRoot } from 'react-dom/client';
import App from './App';

/** Seerr's server-side redirects (`_app.tsx` getInitialProps), done before the first render. */
const redirectTarget = (
  path: string,
  initialized: boolean,
  user?: User
): string | undefined => {
  if (!initialized) {
    return path === '/setup' ? undefined : '/setup';
  }
  if (user) {
    return /^\/(setup|login)/.test(path) ? '/' : undefined;
  }
  return /^\/(login|setup|resetpassword)/.test(path) ? undefined : '/login';
};

const bootstrap = async (root: HTMLElement) => {
  if (import.meta.env.VITE_MOCK === '1') {
    const { installMocks } = await import('./mocks');
    installMocks();
  }

  const { data: currentSettings } = await axios.get<PublicSettingsResponse>(
    '/api/v1/settings/public'
  );

  let user: User | undefined;
  if (currentSettings.ownerCreated) {
    user = await axios
      .get<User>('/api/v1/auth/me')
      .then((res) => res.data)
      .catch(() => undefined);
  }

  const target = redirectTarget(
    window.location.pathname,
    currentSettings.initialized,
    user
  );
  if (target) {
    window.history.replaceState(null, '', target);
  }

  const locale = (user?.settings?.locale ||
    currentSettings.locale) as AvailableLocale;
  await polyfillIntl();
  const messages = await loadLocaleData(locale);

  createRoot(root).render(
    <App
      user={user}
      messages={messages}
      locale={locale}
      currentSettings={currentSettings}
    />
  );
};

const root = document.getElementById('root') as HTMLElement;

bootstrap(root).catch((e) => {
  // eslint-disable-next-line no-console
  console.error(e);
  root.textContent =
    'Unable to reach the Cratearr server. Check that it is running, then reload this page.';
});
