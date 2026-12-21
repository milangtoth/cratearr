import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import SensitiveInput from '@app/components/Common/SensitiveInput';
import CopyButton from '@app/components/Settings/CopyButton';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import defineMessages from '@app/utils/defineMessages';
import { isValidURL } from '@app/utils/urlValidationHelper';
import { ArrowDownOnSquareIcon, BeakerIcon } from '@heroicons/react/24/outline';
import type { LoginSettingsResponse } from '@server/interfaces/api/settingsInterfaces';
import type { MainSettings } from '@server/lib/settings';
import axios from 'axios';
import { Field, Form, Formik } from 'formik';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR, { mutate } from 'swr';
import * as Yup from 'yup';

const messages = defineMessages('components.Settings.SettingsLogin', {
  login: 'Sign-In Methods',
  description:
    'Let people sign in with an account they already have. The owner can always sign in with a password, even when these servers are down.',
  applicationUrl: 'Application URL',
  applicationUrlTip:
    'The address people open Cratearr at. OpenID Connect needs it.',
  jellyfinUrl: 'Jellyfin URL',
  jellyfinUrlTip: 'An address Cratearr can reach. Leave empty to turn off.',
  oidcIssuerUrl: 'OpenID Connect Issuer URL',
  oidcIssuerUrlTip:
    'For example from Authentik. Copy it exactly, including a slash at the end. Leave empty to turn off.',
  oidcClientId: 'Client ID',
  oidcClientIdTip: 'From the provider you created there.',
  oidcClientSecret: 'Client Secret',
  oidcClientSecretTip: 'Stored on the server and never shown again.',
  oidcClientSecretUnchanged: 'Leave empty to keep the current secret',
  oidcName: 'Button Label',
  oidcNameTip: 'The name on the sign-in button, such as Authentik.',
  redirectUri: 'Redirect URI',
  redirectUriTip: 'Enter this at your provider.',
  redirectUriCopied: 'Copied the redirect URI to the clipboard.',
  locked: 'An environment variable sets this.',
  test: 'Test',
  testing: 'Testing…',
  testSuccess: 'The servers answered.',
  testSuccessJellyfin: 'Connected to {server}.',
  testFailure: 'The test failed.',
  saveSuccess: 'Sign-in methods saved successfully!',
  saveFailure: 'Something went wrong while saving settings.',
  validationUrl: 'You must provide a valid URL',
  validationUrlTrailingSlash: 'URL must not end in a trailing slash',
  validationApplicationUrlRequired: 'OpenID Connect needs the application URL',
  validationClientIdRequired: 'You must provide a client ID',
  validationClientSecretRequired: 'You must provide a client secret',
});

const serverMessage = (e: unknown): string | undefined =>
  axios.isAxiosError(e) ? e.response?.data?.message : undefined;

interface SettingsLoginProps {
  /** Setup saves and continues with one button, so no input gets lost. */
  submitLabel?: string;
  onSaved?: () => Promise<void>;
}

const SettingsLogin = ({ submitLabel, onSaved }: SettingsLoginProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [isTesting, setIsTesting] = useState(false);
  const { data: main, mutate: revalidateMain } = useSWR<MainSettings>(
    '/api/v1/settings/main'
  );
  const { data, mutate: revalidate } = useSWR<LoginSettingsResponse>(
    '/api/v1/settings/login'
  );

  if (!data || !main) {
    return <LoadingSpinner />;
  }

  const urlLocked = main.locked.includes('applicationUrl');
  const jellyfinLocked = data.locked.includes('jellyfinUrl');
  const oidcLocked = data.locked.includes('oidcIssuerUrl');

  const url = () =>
    Yup.string().test(
      'valid-url',
      intl.formatMessage(messages.validationUrl),
      isValidURL
    );

  const schema = Yup.object().shape({
    applicationUrl: url()
      .test(
        'no-trailing-slash',
        intl.formatMessage(messages.validationUrlTrailingSlash),
        (value) => !value || !value.endsWith('/')
      )
      .when('oidcIssuerUrl', {
        is: (issuer?: string) => !!issuer,
        then: (field) =>
          field.required(
            intl.formatMessage(messages.validationApplicationUrlRequired)
          ),
      }),
    jellyfinUrl: url(),
    oidcIssuerUrl: url(),
    oidcClientId: Yup.string().when('oidcIssuerUrl', {
      is: (issuer?: string) => !!issuer,
      then: (field) =>
        field.required(intl.formatMessage(messages.validationClientIdRequired)),
    }),
    // The stored secret only goes to the issuer it was entered for
    oidcClientSecret: Yup.string().when('oidcIssuerUrl', {
      is: (issuer?: string) =>
        !!issuer &&
        !oidcLocked &&
        (!data.oidcClientSecretSet || issuer !== data.oidcIssuerUrl),
      then: (field) =>
        field.required(
          intl.formatMessage(messages.validationClientSecretRequired)
        ),
    }),
  });

  const test = async (jellyfinUrl: string, oidcIssuerUrl: string) => {
    setIsTesting(true);
    try {
      const { data: result } = await axios.post<{ jellyfin: string | null }>(
        '/api/v1/settings/login/test',
        { jellyfinUrl, oidcIssuerUrl }
      );
      addToast(
        result.jellyfin
          ? intl.formatMessage(messages.testSuccessJellyfin, {
              server: result.jellyfin,
            })
          : intl.formatMessage(messages.testSuccess),
        { appearance: 'success', autoDismiss: true }
      );
    } catch (e) {
      addToast(serverMessage(e) ?? intl.formatMessage(messages.testFailure), {
        appearance: 'error',
        autoDismiss: true,
      });
    } finally {
      setIsTesting(false);
    }
  };

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.login),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">{intl.formatMessage(messages.login)}</h3>
        <p className="description">
          {intl.formatMessage(messages.description)}
        </p>
      </div>
      <Formik
        initialValues={{
          applicationUrl: main.applicationUrl || window.location.origin,
          jellyfinUrl: data.jellyfinUrl,
          oidcIssuerUrl: data.oidcIssuerUrl,
          oidcClientId: data.oidcClientId,
          oidcClientSecret: '',
          oidcName: data.oidcName,
        }}
        enableReinitialize
        validationSchema={schema}
        onSubmit={async ({ applicationUrl, ...login }) => {
          try {
            await axios.post('/api/v1/settings/main', { applicationUrl });
            await axios.post('/api/v1/settings/login', login);
            await Promise.all([
              revalidate(),
              revalidateMain(),
              mutate('/api/v1/settings/public'),
            ]);
            if (onSaved) {
              await onSaved();
              return;
            }
            addToast(intl.formatMessage(messages.saveSuccess), {
              appearance: 'success',
              autoDismiss: true,
            });
          } catch (e) {
            addToast(
              serverMessage(e) ?? intl.formatMessage(messages.saveFailure),
              { appearance: 'error', autoDismiss: true }
            );
          }
        }}
      >
        {({ errors, touched, values, isSubmitting, isValid }) => {
          const redirectUri = `${values.applicationUrl}/api/v1/auth/oidc/callback`;
          return (
            <Form className="section">
              <div className="form-row">
                <label htmlFor="applicationUrl" className="text-label">
                  {intl.formatMessage(messages.applicationUrl)}
                  <span className="label-tip">
                    {intl.formatMessage(
                      urlLocked ? messages.locked : messages.applicationUrlTip
                    )}
                  </span>
                </label>
                <div className="form-input-area">
                  <div className="form-input-field">
                    <Field
                      id="applicationUrl"
                      name="applicationUrl"
                      type="text"
                      inputMode="url"
                      placeholder="https://music.example.com"
                      disabled={urlLocked}
                    />
                  </div>
                  {errors.applicationUrl && touched.applicationUrl && (
                    <div className="error">{errors.applicationUrl}</div>
                  )}
                </div>
              </div>
              <div className="form-row">
                <label htmlFor="jellyfinUrl" className="text-label">
                  {intl.formatMessage(messages.jellyfinUrl)}
                  <span className="label-tip">
                    {intl.formatMessage(
                      jellyfinLocked ? messages.locked : messages.jellyfinUrlTip
                    )}
                  </span>
                </label>
                <div className="form-input-area">
                  <div className="form-input-field">
                    <Field
                      id="jellyfinUrl"
                      name="jellyfinUrl"
                      type="text"
                      inputMode="url"
                      placeholder="http://jellyfin:8096"
                      disabled={jellyfinLocked}
                    />
                  </div>
                  {errors.jellyfinUrl && touched.jellyfinUrl && (
                    <div className="error">{errors.jellyfinUrl}</div>
                  )}
                </div>
              </div>
              <div className="form-row">
                <label htmlFor="oidcIssuerUrl" className="text-label">
                  {intl.formatMessage(messages.oidcIssuerUrl)}
                  <span className="label-tip">
                    {intl.formatMessage(
                      oidcLocked ? messages.locked : messages.oidcIssuerUrlTip
                    )}
                  </span>
                </label>
                <div className="form-input-area">
                  <div className="form-input-field">
                    <Field
                      id="oidcIssuerUrl"
                      name="oidcIssuerUrl"
                      type="text"
                      inputMode="url"
                      placeholder="https://auth.example.com/application/o/cratearr/"
                      disabled={oidcLocked}
                    />
                  </div>
                  {errors.oidcIssuerUrl && touched.oidcIssuerUrl && (
                    <div className="error">{errors.oidcIssuerUrl}</div>
                  )}
                </div>
              </div>
              {values.oidcIssuerUrl && (
                <>
                  <div className="form-row">
                    <label htmlFor="oidcClientId" className="text-label">
                      {intl.formatMessage(messages.oidcClientId)}
                      <span className="label-tip">
                        {intl.formatMessage(
                          oidcLocked
                            ? messages.locked
                            : messages.oidcClientIdTip
                        )}
                      </span>
                    </label>
                    <div className="form-input-area">
                      <div className="form-input-field">
                        <Field
                          id="oidcClientId"
                          name="oidcClientId"
                          type="text"
                          inputMode="text"
                          placeholder=""
                          disabled={oidcLocked}
                        />
                      </div>
                      {errors.oidcClientId && touched.oidcClientId && (
                        <div className="error">{errors.oidcClientId}</div>
                      )}
                    </div>
                  </div>
                  <div className="form-row">
                    <label htmlFor="oidcClientSecret" className="text-label">
                      {intl.formatMessage(messages.oidcClientSecret)}
                      <span className="label-tip">
                        {intl.formatMessage(
                          oidcLocked
                            ? messages.locked
                            : messages.oidcClientSecretTip
                        )}
                      </span>
                    </label>
                    <div className="form-input-area">
                      <div className="form-input-field">
                        <SensitiveInput
                          as="field"
                          id="oidcClientSecret"
                          name="oidcClientSecret"
                          autoComplete="off"
                          disabled={oidcLocked}
                          placeholder={
                            data.oidcClientSecretSet
                              ? intl.formatMessage(
                                  messages.oidcClientSecretUnchanged
                                )
                              : undefined
                          }
                        />
                      </div>
                      {errors.oidcClientSecret && touched.oidcClientSecret && (
                        <div className="error">{errors.oidcClientSecret}</div>
                      )}
                    </div>
                  </div>
                  <div className="form-row">
                    <label htmlFor="oidcName" className="text-label">
                      {intl.formatMessage(messages.oidcName)}
                      <span className="label-tip">
                        {intl.formatMessage(messages.oidcNameTip)}
                      </span>
                    </label>
                    <div className="form-input-area">
                      <div className="form-input-field">
                        <Field
                          id="oidcName"
                          name="oidcName"
                          type="text"
                          inputMode="text"
                          placeholder="Authentik"
                        />
                      </div>
                      {errors.oidcName && touched.oidcName && (
                        <div className="error">{errors.oidcName}</div>
                      )}
                    </div>
                  </div>
                  <div className="form-row">
                    <label htmlFor="redirectUri" className="text-label">
                      {intl.formatMessage(messages.redirectUri)}
                      <span className="label-tip">
                        {intl.formatMessage(messages.redirectUriTip)}
                      </span>
                    </label>
                    <div className="form-input-area">
                      <div className="form-input-field">
                        <input
                          type="text"
                          id="redirectUri"
                          className="rounded-l-only"
                          value={redirectUri}
                          readOnly
                        />
                        <CopyButton
                          textToCopy={redirectUri}
                          toastMessage={intl.formatMessage(
                            messages.redirectUriCopied
                          )}
                          key={redirectUri}
                        />
                      </div>
                    </div>
                  </div>
                </>
              )}
              <div className="actions">
                <div className="flex justify-end">
                  <Button
                    buttonType="warning"
                    type="button"
                    disabled={
                      isTesting ||
                      isSubmitting ||
                      (!values.jellyfinUrl && !values.oidcIssuerUrl)
                    }
                    onClick={() =>
                      test(values.jellyfinUrl, values.oidcIssuerUrl)
                    }
                  >
                    <BeakerIcon />
                    <span>
                      {intl.formatMessage(
                        isTesting ? messages.testing : messages.test
                      )}
                    </span>
                  </Button>
                  <Button
                    className="ml-3"
                    buttonType="primary"
                    type="submit"
                    disabled={isSubmitting || !isValid}
                  >
                    <ArrowDownOnSquareIcon />
                    <span>
                      {isSubmitting
                        ? intl.formatMessage(globalMessages.saving)
                        : (submitLabel ??
                          intl.formatMessage(globalMessages.save))}
                    </span>
                  </Button>
                </div>
              </div>
            </Form>
          );
        }}
      </Formik>
    </>
  );
};

export default SettingsLogin;
