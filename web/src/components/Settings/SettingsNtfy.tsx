import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import SensitiveInput from '@app/components/Common/SensitiveInput';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import defineMessages from '@app/utils/defineMessages';
import { ArrowDownOnSquareIcon, BeakerIcon } from '@heroicons/react/24/outline';
import axios from 'axios';
import { Field, Form, Formik } from 'formik';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Settings.SettingsNtfy', {
  notifications: 'Notifications',
  description:
    'Sends a push message through ntfy when a request waits for approval, needs a match or fails.',
  url: 'ntfy Topic URL',
  urlTip: 'Server and topic. Leave empty to turn notifications off.',
  token: 'Access Token',
  tokenTip: 'Only if the topic needs one.',
  unchanged: 'Leave empty to keep the current token',
  locked: 'An environment variable sets this.',
  testSuccess: 'Test message sent!',
  saveSuccess: 'Notification settings saved successfully!',
});

interface NtfySettings {
  ntfyUrl: string;
  ntfyTokenSet: boolean;
  locked: string[];
}

const API = '/api/v1/settings/notifications/ntfy';

const SettingsNtfy = () => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const { data, mutate } = useSWR<NtfySettings>(API);

  if (!data) {
    return <LoadingSpinner />;
  }

  const isLocked = data.locked.length > 0;
  const post = async (url: string, values: object, success: string) => {
    try {
      await axios.post(url, values);
      addToast(success, { appearance: 'success', autoDismiss: true });
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
    }
  };

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.notifications),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">
          {intl.formatMessage(messages.notifications)}
        </h3>
        <p className="description">
          {intl.formatMessage(messages.description)}
        </p>
      </div>
      <Formik
        enableReinitialize
        initialValues={{ ntfyUrl: data.ntfyUrl, ntfyToken: '' }}
        onSubmit={async (values) => {
          await post(API, values, intl.formatMessage(messages.saveSuccess));
          await mutate();
        }}
      >
        {({ values, isSubmitting }) => (
          <Form className="section">
            <div className="form-row">
              <label htmlFor="ntfyUrl" className="text-label">
                {intl.formatMessage(messages.url)}
                <span className="label-tip">
                  {intl.formatMessage(
                    isLocked ? messages.locked : messages.urlTip
                  )}
                </span>
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <Field
                    id="ntfyUrl"
                    name="ntfyUrl"
                    type="text"
                    inputMode="url"
                    placeholder="https://ntfy.sh/my-topic"
                    disabled={isLocked}
                  />
                </div>
              </div>
            </div>
            <div className="form-row">
              <label htmlFor="ntfyToken" className="text-label">
                {intl.formatMessage(messages.token)}
                <span className="label-tip">
                  {intl.formatMessage(
                    isLocked ? messages.locked : messages.tokenTip
                  )}
                </span>
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <SensitiveInput
                    as="field"
                    id="ntfyToken"
                    name="ntfyToken"
                    autoComplete="off"
                    disabled={isLocked}
                    placeholder={
                      data.ntfyTokenSet
                        ? intl.formatMessage(messages.unchanged)
                        : undefined
                    }
                  />
                </div>
              </div>
            </div>
            <div className="actions">
              <div className="flex justify-end space-x-3">
                <Button
                  buttonType="warning"
                  disabled={isSubmitting || !values.ntfyUrl}
                  onClick={() =>
                    post(
                      `${API}/test`,
                      values,
                      intl.formatMessage(messages.testSuccess)
                    )
                  }
                >
                  <BeakerIcon />
                  <span>{intl.formatMessage(globalMessages.test)}</span>
                </Button>
                {!isLocked && (
                  <Button
                    buttonType="primary"
                    type="submit"
                    disabled={isSubmitting}
                  >
                    <ArrowDownOnSquareIcon />
                    <span>{intl.formatMessage(globalMessages.save)}</span>
                  </Button>
                )}
              </div>
            </div>
          </Form>
        )}
      </Formik>
    </>
  );
};

export default SettingsNtfy;
