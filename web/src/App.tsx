// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/pages/_app.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Layout from '@app/components/Layout';
import LoadingBar from '@app/components/LoadingBar';
import ServiceWorkerSetup from '@app/components/ServiceWorkerSetup';
import StatusChecker from '@app/components/StatusChecker';
import { InteractionProvider } from '@app/context/InteractionContext';
import { LanguageContext } from '@app/context/LanguageContext';
import { SettingsProvider } from '@app/context/SettingsContext';
import { UserContext } from '@app/context/UserContext';
import useScrollRestoration from '@app/hooks/useScrollRestoration';
import type { User } from '@app/hooks/useUser';
import { Permission, useUser } from '@app/hooks/useUser';
import { loadLocaleData, type Messages } from '@app/i18n/loadLocale';
import { pageRoutes } from '@app/routes';
import type { PublicSettingsResponse } from '@server/interfaces/api/settingsInterfaces';
import type { AvailableLocale } from '@server/types/languages';
import axios from 'axios';
import { RouterBridge, useRouter } from 'next/router';
import { Suspense, useEffect, useState } from 'react';
import { Toaster } from 'react-hot-toast';
import { IntlProvider } from 'react-intl';
import { BrowserRouter, Route, Routes } from 'react-router';
import { SWRConfig } from 'swr';
import NotFound from './pages/404';

const STANDALONE = /^\/(login|setup|resetpassword)/;

export interface AppProps {
  user?: User;
  messages: Messages;
  locale: AvailableLocale;
  currentSettings: PublicSettingsResponse;
}

const Shell = () => {
  const router = useRouter();
  const { hasPermission } = useUser();
  const isStandalone = STANDALONE.test(router.pathname);
  useScrollRestoration();

  useEffect(() => {
    // Not every browser (or TypeScript's DOM lib) has the Badging API
    const badge = navigator as unknown as {
      setAppBadge?: (count: number) => Promise<void>;
      clearAppBadge?: () => Promise<void>;
    };

    const updateBadge = async () => {
      if (!badge.setAppBadge) {
        return;
      }
      if (isStandalone || !hasPermission(Permission.ADMIN)) {
        await badge.clearAppBadge?.();
        return;
      }
      const { data } = await axios.get<{ pending: number }>(
        '/api/v1/request/count'
      );
      if (data.pending > 0) {
        await badge.setAppBadge(data.pending);
      } else {
        await badge.clearAppBadge?.();
      }
    };
    // The badge is cosmetic, so a failed count is not worth reporting
    const handleBadgeUpdate = () => void updateBadge().catch(() => undefined);

    handleBadgeUpdate();
    window.addEventListener('focus', handleBadgeUpdate);
    return () => window.removeEventListener('focus', handleBadgeUpdate);
  }, [hasPermission, isStandalone]);

  const page = (
    <Suspense fallback={null}>
      <Routes>
        {pageRoutes.map(({ path, Component }) => (
          <Route key={path} path={path} element={<Component />} />
        ))}
        <Route path="*" element={<NotFound />} />
      </Routes>
    </Suspense>
  );

  return isStandalone ? page : <Layout>{page}</Layout>;
};

const App = ({ user, messages, locale, currentSettings }: AppProps) => {
  const [loadedMessages, setMessages] = useState(messages);
  const [currentLocale, setLocale] = useState(locale);

  useEffect(() => {
    let isCurrent = true;
    void loadLocaleData(currentLocale).then((data) => {
      if (isCurrent) {
        setMessages(data);
      }
    });
    return () => {
      isCurrent = false;
    };
  }, [currentLocale]);

  return (
    <SWRConfig
      value={{
        fetcher: (url) => axios.get(url).then((res) => res.data),
        fallback: { '/api/v1/auth/me': user },
      }}
    >
      <LanguageContext.Provider value={{ locale: currentLocale, setLocale }}>
        <IntlProvider
          locale={currentLocale}
          defaultLocale="en"
          messages={loadedMessages}
        >
          <BrowserRouter>
            <RouterBridge />
            <LoadingBar />
            <SettingsProvider currentSettings={currentSettings}>
              <InteractionProvider>
                <StatusChecker />
                <ServiceWorkerSetup />
                <UserContext initialUser={user as User}>
                  <Shell />
                </UserContext>
                <Toaster
                  position="top-right"
                  toastOptions={{ duration: 4000 }}
                  containerStyle={{
                    zIndex: 10000,
                    paddingTop: 'env(safe-area-inset-top)',
                  }}
                />
              </InteractionProvider>
            </SettingsProvider>
          </BrowserRouter>
        </IntlProvider>
      </LanguageContext.Provider>
    </SWRConfig>
  );
};

export default App;
