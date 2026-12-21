// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Settings/SonarrModal/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Alert from '@app/components/Common/Alert';
import Modal from '@app/components/Common/Modal';
import SensitiveInput from '@app/components/Common/SensitiveInput';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import defineMessages from '@app/utils/defineMessages';
import { isValidURL } from '@app/utils/urlValidationHelper';
import { Transition } from '@headlessui/react';
import type { LidarrSettings } from '@server/lib/settings';
import axios from 'axios';
import { Field, Formik } from 'formik';
import { useCallback, useEffect, useState } from 'react';
import { useIntl, type MessageDescriptor } from 'react-intl';
import Select from 'react-select';
import * as Yup from 'yup';

type OptionType = {
  value: number;
  label: string;
};

interface LidarrTestResponse {
  version: string;
  profiles: { id: number; name: string }[];
  metadataProfiles: { id: number; name: string }[];
  rootFolders: { id: number; path: string }[];
  tags: { id: number; label: string }[];
}

const messages = defineMessages('components.Settings.LidarrModal', {
  createlidarr: 'Add New Lidarr Server',
  editlidarr: 'Edit Lidarr Server',
  lockedByEnvironment:
    'Environment variables set the address and API key of this server. You can change its other options here.',
  validationNameRequired: 'You must provide a server name',
  validationHostnameRequired: 'You must provide a valid hostname or IP address',
  validationPortRequired: 'You must provide a valid port number',
  validationApiKeyRequired: 'You must provide an API key',
  validationRootFolderRequired: 'You must select a root folder',
  validationProfileRequired: 'You must select a quality profile',
  validationMetadataProfileRequired: 'You must select a metadata profile',
  validationUrl: 'You must provide a valid URL',
  validationUrlTrailingSlash: 'URL must not end in a trailing slash',
  validationBaseUrlLeadingSlash: 'URL base must have a leading slash',
  validationBaseUrlTrailingSlash: 'URL base must not end in a trailing slash',
  toastTestSuccess: 'Connected to Lidarr {version}.',
  toastTestFailure: 'Failed to connect to Lidarr.',
  toastSaveFailure: 'Something went wrong while saving the server.',
  add: 'Add Server',
  defaultserver: 'Default Server',
  secondary: 'Secondary Server',
  secondaryHelp:
    'Only if you have a second Lidarr, for example for another quality. Leave unchecked for a single server.',
  servername: 'Server Name',
  hostname: 'Hostname or IP Address',
  port: 'Port',
  ssl: 'Use SSL',
  apiKey: 'API Key',
  apiKeyHelp: 'Found in Lidarr under Settings > General > Security.',
  apiKeyUnchanged: 'Leave empty to keep the current key',
  baseUrl: 'URL Base',
  baseUrlHelp:
    'If you set a URL Base in Lidarr (Settings > General > Host), enter it here (e.g. /lidarr). Leave blank otherwise.',
  qualityprofile: 'Quality Profile',
  metadataprofile: 'Metadata Profile',
  rootfolder: 'Root Folder',
  tags: 'Tags',
  loading: 'Loading…',
  testFirst: 'Test the connection to load this',
  selectQualityProfile: 'Select quality profile',
  selectMetadataProfile: 'Select metadata profile',
  selectRootFolder: 'Select root folder',
  selecttags: 'Select tags',
  notagoptions: 'No tags.',
  externalUrl: 'External URL',
  externalUrlHelp:
    'For links to Lidarr when the hostname is not reachable from outside your network.',
  syncEnabled: 'Enable Scan',
  syncEnabledHelp:
    'Scan Lidarr for existing music and request status, so users cannot request what you already have.',
  enableSearch: 'Enable Automatic Search',
  enableSearchHelp: 'Start a search in Lidarr when a request is approved.',
  tagRequests: 'Tag Requests',
  tagRequestsHelp:
    "Add a tag with the requester's user ID and display name to each request.",
});

interface LidarrModalProps {
  lidarr: LidarrSettings | null;
  onClose: () => void;
  onSave: () => void;
}

type Connection = Pick<
  LidarrSettings,
  'hostname' | 'port' | 'useSsl' | 'baseUrl'
> & { apiKey: string };

const serverMessage = (e: unknown): string | undefined =>
  axios.isAxiosError(e) ? e.response?.data?.message : undefined;

const LidarrModal = ({ lidarr, onClose, onSave }: LidarrModalProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const locked = lidarr?.locked ?? false;
  const serverId = lidarr?.id;
  const [isValidated, setIsValidated] = useState(false);
  const [isTesting, setIsTesting] = useState(false);
  const [testResponse, setTestResponse] = useState<LidarrTestResponse>({
    version: '',
    profiles: [],
    metadataProfiles: [],
    rootFolders: [],
    tags: [],
  });

  const tagOptions: OptionType[] = testResponse.tags.map((tag) => ({
    label: tag.label,
    value: tag.id,
  }));

  const placeholder = (message: MessageDescriptor) =>
    intl.formatMessage(
      isTesting ? messages.loading : isValidated ? message : messages.testFirst
    );

  const required = (message: MessageDescriptor) =>
    Yup.string().required(intl.formatMessage(message));

  const LidarrSettingsSchema = Yup.object().shape({
    name: required(messages.validationNameRequired),
    hostname: required(messages.validationHostnameRequired),
    port: Yup.number()
      .typeError(intl.formatMessage(messages.validationPortRequired))
      .integer(intl.formatMessage(messages.validationPortRequired))
      .min(1, intl.formatMessage(messages.validationPortRequired))
      .max(65535, intl.formatMessage(messages.validationPortRequired))
      .required(intl.formatMessage(messages.validationPortRequired)),
    apiKey: lidarr ? Yup.string() : required(messages.validationApiKeyRequired),
    activeProfileId: required(messages.validationProfileRequired),
    activeMetadataProfileId: required(
      messages.validationMetadataProfileRequired
    ),
    activeDirectory: required(messages.validationRootFolderRequired),
    externalUrl: Yup.string()
      .test('valid-url', intl.formatMessage(messages.validationUrl), isValidURL)
      .test(
        'no-trailing-slash',
        intl.formatMessage(messages.validationUrlTrailingSlash),
        (value) => !value || !value.endsWith('/')
      ),
    baseUrl: Yup.string()
      .test(
        'leading-slash',
        intl.formatMessage(messages.validationBaseUrlLeadingSlash),
        (value) => !value || value.startsWith('/')
      )
      .test(
        'no-trailing-slash',
        intl.formatMessage(messages.validationBaseUrlTrailingSlash),
        (value) => !value || !value.endsWith('/')
      ),
  });

  const testConnection = useCallback(
    async (connection: Connection, quiet = false) => {
      setIsTesting(true);
      try {
        const { data } = await axios.post<LidarrTestResponse>(
          '/api/v1/settings/lidarr/test',
          { ...connection, id: serverId }
        );
        setTestResponse(data);
        setIsValidated(true);
        if (!quiet) {
          addToast(
            intl.formatMessage(messages.toastTestSuccess, {
              version: data.version,
            }),
            { appearance: 'success', autoDismiss: true }
          );
        }
      } catch (e) {
        setIsValidated(false);
        addToast(
          serverMessage(e) ?? intl.formatMessage(messages.toastTestFailure),
          { appearance: 'error', autoDismiss: true }
        );
      } finally {
        setIsTesting(false);
      }
    },
    [addToast, intl, serverId]
  );

  // Load the choices of a saved server; the server fills in its API key.
  useEffect(() => {
    if (lidarr) {
      const { hostname, port, useSsl, baseUrl } = lidarr;
      testConnection({ hostname, port, useSsl, baseUrl, apiKey: '' }, true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <Transition
      as="div"
      appear
      show
      enter="transition-opacity ease-in-out duration-300"
      enterFrom="opacity-0"
      enterTo="opacity-100"
      leave="transition-opacity ease-in-out duration-300"
      leaveFrom="opacity-100"
      leaveTo="opacity-0"
    >
      <Formik
        initialValues={{
          name: lidarr?.name ?? '',
          hostname: lidarr?.hostname ?? '',
          port: lidarr?.port ?? 8686,
          useSsl: lidarr?.useSsl ?? false,
          apiKey: '',
          baseUrl: lidarr?.baseUrl ?? '',
          activeProfileId: lidarr?.activeProfileId ?? '',
          activeMetadataProfileId: lidarr?.activeMetadataProfileId ?? '',
          activeDirectory: lidarr?.activeDirectory ?? '',
          tags: lidarr?.tags ?? [],
          isDefault: lidarr?.isDefault ?? true,
          isSecondary: lidarr?.isSecondary ?? false,
          externalUrl: lidarr?.externalUrl ?? '',
          syncEnabled: lidarr?.syncEnabled ?? true,
          enableSearch: !lidarr?.preventSearch,
          tagRequests: lidarr?.tagRequests ?? false,
        }}
        validationSchema={LidarrSettingsSchema}
        onSubmit={async ({ enableSearch, ...values }) => {
          const nameOf = (
            profiles: { id: number; name: string }[],
            id: number | string
          ) => profiles.find((profile) => profile.id === Number(id))?.name;
          const submission = {
            ...values,
            port: Number(values.port),
            activeProfileId: Number(values.activeProfileId),
            activeProfileName: nameOf(
              testResponse.profiles,
              values.activeProfileId
            ),
            activeMetadataProfileId: Number(values.activeMetadataProfileId),
            activeMetadataProfileName: nameOf(
              testResponse.metadataProfiles,
              values.activeMetadataProfileId
            ),
            preventSearch: !enableSearch,
          };
          try {
            if (lidarr) {
              await axios.put(
                `/api/v1/settings/lidarr/${lidarr.id}`,
                submission
              );
            } else {
              await axios.post('/api/v1/settings/lidarr', submission);
            }
            onSave();
          } catch (e) {
            addToast(
              serverMessage(e) ?? intl.formatMessage(messages.toastSaveFailure),
              { appearance: 'error', autoDismiss: true }
            );
          }
        }}
      >
        {({
          errors,
          touched,
          values,
          handleSubmit,
          setFieldValue,
          isSubmitting,
          isValid,
        }) => {
          return (
            <Modal
              onCancel={onClose}
              okButtonType="primary"
              okText={
                isSubmitting
                  ? intl.formatMessage(globalMessages.saving)
                  : lidarr
                    ? intl.formatMessage(globalMessages.save)
                    : intl.formatMessage(messages.add)
              }
              secondaryButtonType="warning"
              secondaryText={
                isTesting
                  ? intl.formatMessage(globalMessages.testing)
                  : intl.formatMessage(globalMessages.test)
              }
              onSecondary={() =>
                testConnection({
                  hostname: values.hostname,
                  port: Number(values.port),
                  useSsl: values.useSsl,
                  baseUrl: values.baseUrl,
                  apiKey: values.apiKey,
                })
              }
              secondaryDisabled={
                (!values.apiKey && !lidarr) ||
                !values.hostname ||
                !values.port ||
                isTesting ||
                isSubmitting
              }
              okDisabled={!isValidated || isSubmitting || isTesting || !isValid}
              onOk={() => handleSubmit()}
              title={intl.formatMessage(
                lidarr ? messages.editlidarr : messages.createlidarr
              )}
            >
              <div className="mb-6">
                {locked && (
                  <Alert
                    title={intl.formatMessage(messages.lockedByEnvironment)}
                    type="info"
                  />
                )}
                <div className="form-row">
                  <label htmlFor="isDefault" className="checkbox-label">
                    {intl.formatMessage(messages.defaultserver)}
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="isDefault"
                      name="isDefault"
                      disabled={locked}
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="isSecondary" className="checkbox-label">
                    {intl.formatMessage(messages.secondary)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.secondaryHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="isSecondary"
                      name="isSecondary"
                      disabled={locked}
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="name" className="text-label">
                    {intl.formatMessage(messages.servername)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        id="name"
                        name="name"
                        type="text"
                        inputMode="text"
                      />
                    </div>
                    {errors.name && touched.name && (
                      <div className="error">{errors.name}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="hostname" className="text-label">
                    {intl.formatMessage(messages.hostname)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <span className="protocol">
                        {values.useSsl ? 'https://' : 'http://'}
                      </span>
                      <Field
                        id="hostname"
                        name="hostname"
                        type="text"
                        inputMode="url"
                        className="rounded-r-only"
                        disabled={locked}
                        onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                          setIsValidated(false);
                          setFieldValue('hostname', e.target.value);
                        }}
                      />
                    </div>
                    {errors.hostname && touched.hostname && (
                      <div className="error">{errors.hostname}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="port" className="text-label">
                    {intl.formatMessage(messages.port)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        id="port"
                        name="port"
                        type="text"
                        inputMode="numeric"
                        className="short"
                        disabled={locked}
                        onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                          setIsValidated(false);
                          setFieldValue('port', e.target.value);
                        }}
                      />
                    </div>
                    {errors.port && touched.port && (
                      <div className="error">{errors.port}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="useSsl" className="checkbox-label">
                    {intl.formatMessage(messages.ssl)}
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="useSsl"
                      name="useSsl"
                      disabled={locked}
                      onChange={() => {
                        setIsValidated(false);
                        setFieldValue('useSsl', !values.useSsl);
                      }}
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="apiKey" className="text-label">
                    {intl.formatMessage(messages.apiKey)}
                    {!lidarr && <span className="label-required">*</span>}
                    <span className="label-tip">
                      {intl.formatMessage(messages.apiKeyHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <SensitiveInput
                        as="field"
                        id="apiKey"
                        name="apiKey"
                        autoComplete="off"
                        disabled={locked}
                        placeholder={
                          lidarr
                            ? intl.formatMessage(messages.apiKeyUnchanged)
                            : undefined
                        }
                        onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                          setIsValidated(false);
                          setFieldValue('apiKey', e.target.value);
                        }}
                      />
                    </div>
                    {errors.apiKey && touched.apiKey && (
                      <div className="error">{errors.apiKey}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="baseUrl" className="text-label">
                    {intl.formatMessage(messages.baseUrl)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.baseUrlHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        id="baseUrl"
                        name="baseUrl"
                        type="text"
                        inputMode="url"
                        disabled={locked}
                        onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                          setIsValidated(false);
                          setFieldValue('baseUrl', e.target.value);
                        }}
                      />
                    </div>
                    {errors.baseUrl && touched.baseUrl && (
                      <div className="error">{errors.baseUrl}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="activeProfileId" className="text-label">
                    {intl.formatMessage(messages.qualityprofile)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        as="select"
                        id="activeProfileId"
                        name="activeProfileId"
                        disabled={!isValidated || isTesting}
                      >
                        <option value="">
                          {placeholder(messages.selectQualityProfile)}
                        </option>
                        {testResponse.profiles.map((item) => (
                          <option key={item.id} value={item.id}>
                            {item.name}
                          </option>
                        ))}
                      </Field>
                    </div>
                    {errors.activeProfileId && touched.activeProfileId && (
                      <div className="error">{errors.activeProfileId}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label
                    htmlFor="activeMetadataProfileId"
                    className="text-label"
                  >
                    {intl.formatMessage(messages.metadataprofile)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        as="select"
                        id="activeMetadataProfileId"
                        name="activeMetadataProfileId"
                        disabled={!isValidated || isTesting}
                      >
                        <option value="">
                          {placeholder(messages.selectMetadataProfile)}
                        </option>
                        {testResponse.metadataProfiles.map((item) => (
                          <option key={item.id} value={item.id}>
                            {item.name}
                          </option>
                        ))}
                      </Field>
                    </div>
                    {errors.activeMetadataProfileId &&
                      touched.activeMetadataProfileId && (
                        <div className="error">
                          {errors.activeMetadataProfileId}
                        </div>
                      )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="activeDirectory" className="text-label">
                    {intl.formatMessage(messages.rootfolder)}
                    <span className="label-required">*</span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        as="select"
                        id="activeDirectory"
                        name="activeDirectory"
                        disabled={!isValidated || isTesting}
                      >
                        <option value="">
                          {placeholder(messages.selectRootFolder)}
                        </option>
                        {testResponse.rootFolders.map((item) => (
                          <option key={item.id} value={item.path}>
                            {item.path}
                          </option>
                        ))}
                      </Field>
                    </div>
                    {errors.activeDirectory && touched.activeDirectory && (
                      <div className="error">{errors.activeDirectory}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="tags" className="text-label">
                    {intl.formatMessage(messages.tags)}
                  </label>
                  <div className="form-input-area">
                    <Select<OptionType, true>
                      inputId="tags"
                      options={tagOptions}
                      isMulti
                      isDisabled={!isValidated || isTesting}
                      isLoading={isTesting}
                      placeholder={placeholder(messages.selecttags)}
                      className="react-select-container"
                      classNamePrefix="react-select"
                      value={tagOptions.filter((option) =>
                        values.tags.includes(option.value)
                      )}
                      onChange={(value) =>
                        setFieldValue(
                          'tags',
                          value.map((option) => option.value)
                        )
                      }
                      noOptionsMessage={() =>
                        intl.formatMessage(messages.notagoptions)
                      }
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="externalUrl" className="text-label">
                    {intl.formatMessage(messages.externalUrl)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.externalUrlHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <div className="form-input-field">
                      <Field
                        id="externalUrl"
                        name="externalUrl"
                        type="text"
                        inputMode="url"
                      />
                    </div>
                    {errors.externalUrl && touched.externalUrl && (
                      <div className="error">{errors.externalUrl}</div>
                    )}
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="syncEnabled" className="checkbox-label">
                    {intl.formatMessage(messages.syncEnabled)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.syncEnabledHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="syncEnabled"
                      name="syncEnabled"
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="enableSearch" className="checkbox-label">
                    {intl.formatMessage(messages.enableSearch)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.enableSearchHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="enableSearch"
                      name="enableSearch"
                    />
                  </div>
                </div>
                <div className="form-row">
                  <label htmlFor="tagRequests" className="checkbox-label">
                    {intl.formatMessage(messages.tagRequests)}
                    <span className="label-tip">
                      {intl.formatMessage(messages.tagRequestsHelp)}
                    </span>
                  </label>
                  <div className="form-input-area">
                    <Field
                      type="checkbox"
                      id="tagRequests"
                      name="tagRequests"
                    />
                  </div>
                </div>
              </div>
            </Modal>
          );
        }}
      </Formik>
    </Transition>
  );
};

export default LidarrModal;
