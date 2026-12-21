// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Login/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import JellyfinLogo from '@app/assets/services/jellyfin-icon.svg';
import Alert from '@app/components/Common/Alert';
import Button from '@app/components/Common/Button';
import PageTitle from '@app/components/Common/PageTitle';
import LanguagePicker from '@app/components/Layout/LanguagePicker';
import JellyfinLogin from '@app/components/Login/JellyfinLogin';
import LocalLogin from '@app/components/Login/LocalLogin';
import useSettings from '@app/hooks/useSettings';
import { useUser } from '@app/hooks/useUser';
import defineMessages from '@app/utils/defineMessages';
import { KeyIcon } from '@heroicons/react/24/outline';
import { ApiErrorCode } from '@server/constants/error';
import { MediaServerType, ServerType } from '@server/constants/server';
import Image from 'next/image';
import { useRouter } from 'next/router';
import { useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';
import { CSSTransition, SwitchTransition } from 'react-transition-group';

const messages = defineMessages('components.Login', {
  signin: 'Sign In',
  signinheader: 'Sign in to continue',
  orsigninwith: 'Or sign in with',
  singlesignon: 'Single Sign-On',
  ownerpassword: 'Owner password',
  oidcerror: 'The sign-in did not work. Please try again.',
  newusersdisabled:
    'You do not have an account here yet. Ask an administrator to let you in.',
});

const Login = () => {
  const intl = useIntl();
  const router = useRouter();
  const { currentSettings } = useSettings();
  const { user, revalidate } = useUser();
  const { localLogin, mediaServerLogin, oidcLogin } = currentSettings;

  // The owner can always use a password, so that form stays within reach.
  const [form, setForm] = useState<'jellyfin' | 'local' | undefined>(
    mediaServerLogin
      ? 'jellyfin'
      : localLogin || !oidcLogin
        ? 'local'
        : undefined
  );
  const formRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (user) {
      router.push('/');
    }
  }, [user, router]);

  const otherMethods = (oidcLogin || mediaServerLogin || form !== 'local') && (
    <div className="flex w-full flex-wrap gap-2">
      {oidcLogin && (
        <Button
          as="a"
          href="/api/v1/auth/oidc/login"
          data-testid="oidc-login-button"
          className="flex-1 bg-transparent"
        >
          <KeyIcon />
          <span>
            {currentSettings.oidcName ||
              intl.formatMessage(messages.singlesignon)}
          </span>
        </Button>
      )}
      {mediaServerLogin && form !== 'jellyfin' && (
        <Button
          data-testid="mediaserver-login-button"
          className="flex-1 bg-transparent"
          onClick={() => setForm('jellyfin')}
        >
          <JellyfinLogo />
          <span>{ServerType.JELLYFIN}</span>
        </Button>
      )}
      {form !== 'local' && (
        <Button
          data-testid="local-login-button"
          className="flex-1 bg-transparent"
          onClick={() => setForm('local')}
        >
          <img src="/os_icon.svg" alt="" className="mr-2 h-5" />
          <span>
            {localLogin
              ? currentSettings.applicationTitle
              : intl.formatMessage(messages.ownerpassword)}
          </span>
        </Button>
      )}
    </div>
  );

  return (
    <div className="relative flex min-h-screen flex-col bg-gray-900 py-14">
      <PageTitle title={intl.formatMessage(messages.signin)} />
      <div className="absolute right-4 top-4 z-50">
        <LanguagePicker />
      </div>
      <div className="relative z-40 mt-10 flex flex-col items-center px-4 sm:mx-auto sm:w-full sm:max-w-md">
        <div className="relative h-48 w-full max-w-full">
          <Image src="/logo_stacked.svg" alt="Logo" fill />
        </div>
      </div>
      <div className="relative z-50 mt-8 sm:mx-auto sm:w-full sm:max-w-md">
        <div className="bg-gray-800/50 px-10 py-8 shadow sm:rounded-lg">
          {router.query.error && (
            <Alert
              title={intl.formatMessage(
                router.query.error === ApiErrorCode.NewUsersDisabled
                  ? messages.newusersdisabled
                  : messages.oidcerror
              )}
              type="error"
            />
          )}
          {form ? (
            <SwitchTransition mode="out-in">
              <CSSTransition
                key={form}
                nodeRef={formRef}
                timeout={{ enter: 300, exit: 150 }}
                onEntered={() => {
                  document
                    .querySelector<HTMLInputElement>('#email, #username')
                    ?.focus();
                }}
                classNames={{
                  enter: 'opacity-0',
                  enterActive: 'transition-opacity duration-300 opacity-100',
                  exit: 'opacity-100',
                  exitActive: 'transition-opacity duration-150 opacity-0',
                }}
              >
                <div ref={formRef} className="button-container">
                  {form === 'jellyfin' ? (
                    <JellyfinLogin
                      serverType={MediaServerType.JELLYFIN}
                      revalidate={revalidate}
                    />
                  ) : (
                    <LocalLogin revalidate={revalidate} />
                  )}
                </div>
              </CSSTransition>
            </SwitchTransition>
          ) : (
            <h2 className="mb-6 text-center text-lg font-bold text-neutral-200">
              {intl.formatMessage(messages.signinheader)}
            </h2>
          )}
          {form && otherMethods && (
            <div className="flex items-center py-5">
              <div className="flex-grow border-t border-gray-600" />
              <span className="mx-2 flex-shrink text-sm text-gray-400">
                {intl.formatMessage(messages.orsigninwith)}
              </span>
              <div className="flex-grow border-t border-gray-600" />
            </div>
          )}
          {otherMethods}
        </div>
      </div>
    </div>
  );
};

export default Login;
