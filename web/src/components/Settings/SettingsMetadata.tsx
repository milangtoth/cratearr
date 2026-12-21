import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import SensitiveInput from '@app/components/Common/SensitiveInput';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import defineMessages from '@app/utils/defineMessages';
import { ArrowDownOnSquareIcon, TrashIcon } from '@heroicons/react/24/outline';
import axios from 'axios';
import { Form, Formik } from 'formik';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Settings.SettingsMetadata', {
  metadata: 'Metadata',
  description:
    'Search asks Lidarr first, then Deezer, then Apple. They need no setup here.',
  lastfmApiKey: 'Last.fm API Key',
  lastfmApiKeyTip:
    'Optional. Adds biographies and genres for artists that Lidarr has none for. Create a key at last.fm/api.',
  unchanged: 'Leave empty to keep the current key',
  remove: 'Remove Key',
  locked: 'An environment variable sets this.',
  saveSuccess: 'Metadata settings saved successfully!',
  saveFailure: 'Something went wrong while saving settings.',
});

interface MetadataSettings {
  lastfmApiKeySet: boolean;
  locked: string[];
}

const SettingsMetadata = () => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const { data, mutate } = useSWR<MetadataSettings>(
    '/api/v1/settings/metadata'
  );

  if (!data) {
    return <LoadingSpinner />;
  }

  const locked = data.locked.includes('lastfmApiKey');
  const save = async (lastfmApiKey: string) => {
    try {
      await axios.post('/api/v1/settings/metadata', { lastfmApiKey });
      addToast(intl.formatMessage(messages.saveSuccess), {
        appearance: 'success',
        autoDismiss: true,
      });
    } catch {
      addToast(intl.formatMessage(messages.saveFailure), {
        appearance: 'error',
        autoDismiss: true,
      });
    } finally {
      mutate();
    }
  };

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.metadata),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">{intl.formatMessage(messages.metadata)}</h3>
        <p className="description">
          {intl.formatMessage(messages.description)}
        </p>
      </div>
      <Formik
        initialValues={{ lastfmApiKey: '' }}
        onSubmit={async ({ lastfmApiKey }, { resetForm }) => {
          await save(lastfmApiKey.trim());
          resetForm();
        }}
      >
        {({ values, isSubmitting }) => (
          <Form className="section">
            <div className="form-row">
              <label htmlFor="lastfmApiKey" className="text-label">
                {intl.formatMessage(messages.lastfmApiKey)}
                <span className="label-tip">
                  {intl.formatMessage(
                    locked ? messages.locked : messages.lastfmApiKeyTip
                  )}
                </span>
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <SensitiveInput
                    as="field"
                    id="lastfmApiKey"
                    name="lastfmApiKey"
                    autoComplete="off"
                    disabled={locked}
                    placeholder={
                      data.lastfmApiKeySet
                        ? intl.formatMessage(messages.unchanged)
                        : undefined
                    }
                  />
                </div>
              </div>
            </div>
            {!locked && (
              <div className="actions">
                <div className="flex justify-end space-x-3">
                  {data.lastfmApiKeySet && (
                    <Button
                      buttonType="danger"
                      disabled={isSubmitting}
                      onClick={() => save('')}
                    >
                      <TrashIcon />
                      <span>{intl.formatMessage(messages.remove)}</span>
                    </Button>
                  )}
                  <Button
                    buttonType="primary"
                    type="submit"
                    disabled={isSubmitting || !values.lastfmApiKey.trim()}
                  >
                    <ArrowDownOnSquareIcon />
                    <span>{intl.formatMessage(globalMessages.save)}</span>
                  </Button>
                </div>
              </div>
            )}
          </Form>
        )}
      </Formik>
    </>
  );
};

export default SettingsMetadata;
