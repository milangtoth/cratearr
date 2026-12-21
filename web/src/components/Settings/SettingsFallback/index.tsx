import Alert from '@app/components/Common/Alert';
import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type {
  FallbackFolder,
  FallbackHealth,
  FallbackSettings,
} from '@app/types/fallback';
import defineMessages from '@app/utils/defineMessages';
import {
  ArrowDownOnSquareIcon,
  ArrowPathIcon,
} from '@heroicons/react/24/outline';
import axios from 'axios';
import { Field, Form, Formik } from 'formik';
import { useState } from 'react';
import { useIntl, type IntlShape } from 'react-intl';
import useSWR, { mutate as mutateGlobal } from 'swr';

const messages = defineMessages('components.Settings.SettingsFallback', {
  fallback: 'Fallback',
  description:
    'When Lidarr cannot get an album, Cratearr can find it on YouTube and download it instead. The audio is lossy, never lossless, and you are responsible for having the right to download the music.',
  enable: 'Use the fallback',
  enableTip:
    'Off by default. While it is off, Cratearr never runs yt-dlp, deno or ffmpeg.',
  triggers: 'Start automatically',
  triggersTip:
    'Each album gets one automatic try. After that, only a person starts another. Managers can always fetch an album by hand.',
  unmapped: 'No match found',
  unmappedTip: 'Hours an album waits for a match before the fallback starts',
  unreachable: 'Lidarr unreachable',
  unreachableTip: 'Hours Cratearr keeps failing to reach Lidarr',
  notGrabbed: 'Nothing grabbed',
  notGrabbedTip: 'Days after sending an album to Lidarr without a download',
  hours: 'hours',
  days: 'days',
  invalidNumber: 'Enter a whole number, 1 or more.',
  lidarrStagingPath: 'Staging Folder in Lidarr',
  lidarrStagingPathTip:
    'How Lidarr sees the staging folder. Leave empty if the path is the same.',
  rateLimit: 'Speed Limit (KB/s)',
  rateLimitTip: 'Leave empty for no limit.',
  saveSuccess: 'Fallback settings saved successfully!',
  health: 'Health',
  healthOff: 'Turn the fallback on and save to check that it can run.',
  available: 'The fallback is ready.',
  unavailable: 'The fallback is not available',
  programs: 'Programs',
  folders: 'Folders',
  staging: 'Staging folder',
  library: 'Library folder',
  libraryTip: 'Optional. For music Lidarr does not know.',
  notSet: 'Not set. Set {variable}.',
  cookies: 'Cookies',
  cookiesFound: 'Found (/data/cookies.txt)',
  cookiesMissing:
    'Not found. Optional: put a cookies.txt at /data/cookies.txt.',
  lastSuccess: 'Last success',
  lastError: 'Last error',
  never: 'Never',
  none: 'None',
  pausedUntil: 'Paused until',
  paused:
    'YouTube asked Cratearr to slow down, so downloads wait until {time}.',
  outdated: 'yt-dlp is out of date. Update it so downloads keep working.',
  checkAgain: 'Check Again',
  checking: 'Checking…',
  ok: 'OK',
  problem: 'Problem',
  missing: 'Not found',
});

const API = '/api/v1/settings/fallback';

const formatDate = (intl: IntlShape, date: string) =>
  intl.formatDate(date, { dateStyle: 'medium', timeStyle: 'short' });

const Row = ({
  name,
  children,
}: {
  name: React.ReactNode;
  children: React.ReactNode;
}) => (
  <div className="py-2 sm:grid sm:grid-cols-3 sm:gap-4">
    <dt className="text-sm font-medium text-gray-300">{name}</dt>
    <dd className="mt-1 min-w-0 break-words text-sm text-gray-100 sm:col-span-2 sm:mt-0">
      {children}
    </dd>
  </div>
);

const Folder = ({
  name,
  tip,
  variable,
  folder,
}: {
  name: string;
  tip?: string;
  variable: string;
  folder: FallbackFolder;
}) => {
  const intl = useIntl();
  return (
    <Row
      name={
        <>
          {name}
          {tip && (
            <span className="block font-normal text-gray-400">{tip}</span>
          )}
        </>
      }
    >
      {folder.path ? (
        <code className="text-gray-100">{folder.path}</code>
      ) : (
        intl.formatMessage(messages.notSet, {
          variable: <code key="variable">{variable}</code>,
        })
      )}
      {folder.error && (
        <span className="block text-red-400">
          {intl.formatMessage(messages.problem)}: {folder.error}
        </span>
      )}
    </Row>
  );
};

const HealthCard = ({
  health,
  onCheck,
  checking,
}: {
  health: FallbackHealth;
  onCheck: () => void;
  checking: boolean;
}) => {
  const intl = useIntl();
  return (
    <section className="section mt-8" aria-labelledby="fallback-health">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="fallback-health" className="heading">
          {intl.formatMessage(messages.health)}
        </h3>
        <Button buttonType="default" disabled={checking} onClick={onCheck}>
          <ArrowPathIcon className={checking ? 'animate-spin' : ''} />
          <span>
            {intl.formatMessage(
              checking ? messages.checking : messages.checkAgain
            )}
          </span>
        </Button>
      </div>
      <div className="mt-4" aria-live="polite">
        {health.available ? (
          <Alert type="info" title={intl.formatMessage(messages.available)} />
        ) : (
          <Alert type="error" title={intl.formatMessage(messages.unavailable)}>
            {health.reason}
          </Alert>
        )}
        {health.ytDlpOutdated && (
          <Alert type="warning" title={intl.formatMessage(messages.outdated)} />
        )}
        {health.pausedUntil && (
          <Alert type="warning">
            {intl.formatMessage(messages.paused, {
              time: formatDate(intl, health.pausedUntil),
            })}
          </Alert>
        )}
      </div>
      <dl className="divide-y divide-gray-700">
        {health.programs.map((program) => (
          <Row key={program.name} name={program.name}>
            {program.error ? (
              <span className="text-red-400">
                {intl.formatMessage(messages.missing)}: {program.error}
              </span>
            ) : (
              <span>
                <span className="sr-only">
                  {intl.formatMessage(messages.ok)}:{' '}
                </span>
                {program.version ?? intl.formatMessage(messages.ok)}
              </span>
            )}
          </Row>
        ))}
        <Folder
          name={intl.formatMessage(messages.staging)}
          variable="CRATEARR_FALLBACK_STAGING_DIR"
          folder={health.stagingDir}
        />
        <Folder
          name={intl.formatMessage(messages.library)}
          tip={intl.formatMessage(messages.libraryTip)}
          variable="CRATEARR_FALLBACK_LIBRARY_DIR"
          folder={health.libraryDir}
        />
        <Row name={intl.formatMessage(messages.cookies)}>
          {intl.formatMessage(
            health.cookies ? messages.cookiesFound : messages.cookiesMissing
          )}
        </Row>
        <Row name={intl.formatMessage(messages.lastSuccess)}>
          {health.lastSuccessAt
            ? formatDate(intl, health.lastSuccessAt)
            : intl.formatMessage(messages.never)}
        </Row>
        <Row name={intl.formatMessage(messages.lastError)}>
          {health.lastError ? (
            <span className="text-red-400">{health.lastError}</span>
          ) : (
            intl.formatMessage(messages.none)
          )}
        </Row>
      </dl>
    </section>
  );
};

type Values = {
  enabled: boolean;
  unmappedEnabled: boolean;
  unmappedHours: string;
  unreachableEnabled: boolean;
  unreachableHours: string;
  notGrabbedEnabled: boolean;
  notGrabbedDays: string;
  lidarrStagingPath: string;
  rateLimitKbps: string;
};

const toValues = (s: FallbackSettings): Values => ({
  enabled: s.enabled,
  unmappedEnabled: s.triggers.unmapped.enabled,
  unmappedHours: String(s.triggers.unmapped.hours),
  unreachableEnabled: s.triggers.unreachable.enabled,
  unreachableHours: String(s.triggers.unreachable.hours),
  notGrabbedEnabled: s.triggers.notGrabbed.enabled,
  notGrabbedDays: String(s.triggers.notGrabbed.days),
  lidarrStagingPath: s.lidarrStagingPath,
  rateLimitKbps: s.rateLimitKbps ? String(s.rateLimitKbps) : '',
});

const toSettings = (v: Values): FallbackSettings => ({
  enabled: v.enabled,
  triggers: {
    unmapped: { enabled: v.unmappedEnabled, hours: Number(v.unmappedHours) },
    unreachable: {
      enabled: v.unreachableEnabled,
      hours: Number(v.unreachableHours),
    },
    notGrabbed: {
      enabled: v.notGrabbedEnabled,
      days: Number(v.notGrabbedDays),
    },
  },
  lidarrStagingPath: v.lidarrStagingPath.trim(),
  rateLimitKbps: v.rateLimitKbps ? Number(v.rateLimitKbps) : null,
});

const isCount = (value: string) => /^[1-9]\d*$/.test(value);

const SettingsFallback = () => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const { data, mutate } = useSWR<FallbackSettings>(API);
  // Not asked while the fallback is off: that would start programs
  const { data: health, mutate: mutateHealth } = useSWR<FallbackHealth>(
    data?.enabled ? `${API}/health` : null
  );
  const [checking, setChecking] = useState(false);

  if (!data) {
    return <LoadingSpinner />;
  }

  const showError = (e: unknown) => {
    const message = axios.isAxiosError(e) && e.response?.data?.message;
    addToast(message || intl.formatMessage(globalMessages.error), {
      appearance: 'error',
      autoDismiss: true,
    });
  };

  const check = async () => {
    setChecking(true);
    try {
      const { data: result } = await axios.post<FallbackHealth>(
        `${API}/health`
      );
      await mutateHealth(result, false);
    } catch (e) {
      showError(e);
    } finally {
      setChecking(false);
    }
  };

  const triggers = [
    [
      'unmapped',
      'unmappedHours',
      messages.unmapped,
      messages.unmappedTip,
      messages.hours,
    ],
    [
      'unreachable',
      'unreachableHours',
      messages.unreachable,
      messages.unreachableTip,
      messages.hours,
    ],
    [
      'notGrabbed',
      'notGrabbedDays',
      messages.notGrabbed,
      messages.notGrabbedTip,
      messages.days,
    ],
  ] as const;

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.fallback),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">{intl.formatMessage(messages.fallback)}</h3>
        <p className="description">
          {intl.formatMessage(messages.description)}
        </p>
      </div>
      <Formik<Values>
        enableReinitialize
        initialValues={toValues(data)}
        validate={(values) => {
          const errors: Partial<Record<keyof Values, string>> = {};
          for (const key of [
            'unmappedHours',
            'unreachableHours',
            'notGrabbedDays',
            'rateLimitKbps',
          ] as const) {
            if (
              (key !== 'rateLimitKbps' || values[key]) &&
              !isCount(values[key])
            ) {
              errors[key] = intl.formatMessage(messages.invalidNumber);
            }
          }
          return errors;
        }}
        onSubmit={async (values) => {
          try {
            await axios.post(API, toSettings(values));
            addToast(intl.formatMessage(messages.saveSuccess), {
              appearance: 'success',
              autoDismiss: true,
            });
          } catch (e) {
            showError(e);
          }
          await mutate();
          await mutateHealth();
          // The menu and badges follow what is on and available
          await mutateGlobal('/api/v1/settings/public');
        }}
      >
        {({ values, errors, touched, isSubmitting, isValid }) => (
          <Form className="section">
            <div className="form-row">
              <label htmlFor="enabled" className="checkbox-label">
                {intl.formatMessage(messages.enable)}
                <span className="label-tip">
                  {intl.formatMessage(messages.enableTip)}
                </span>
              </label>
              <div className="form-input-area">
                <Field type="checkbox" id="enabled" name="enabled" />
              </div>
            </div>
            <div
              role="group"
              aria-labelledby="fallback-triggers"
              className="mt-8"
            >
              <span id="fallback-triggers" className="group-label">
                {intl.formatMessage(messages.triggers)}
                <span className="label-tip">
                  {intl.formatMessage(messages.triggersTip)}
                </span>
              </span>
              {triggers.map(([name, hoursKey, label, tip, unit]) => {
                const error = touched[hoursKey] && errors[hoursKey];
                return (
                  <div className="form-row" key={name}>
                    <label
                      htmlFor={`${name}Enabled`}
                      className="checkbox-label"
                    >
                      {intl.formatMessage(label)}
                      <span className="label-tip">
                        {intl.formatMessage(tip)}
                      </span>
                    </label>
                    <div className="form-input-area">
                      <div className="flex items-center space-x-3">
                        <Field
                          type="checkbox"
                          id={`${name}Enabled`}
                          name={`${name}Enabled`}
                        />
                        <div className="w-24 flex-shrink-0">
                          <Field
                            type="text"
                            inputMode="numeric"
                            id={hoursKey}
                            name={hoursKey}
                            disabled={!values[`${name}Enabled`]}
                            aria-label={`${intl.formatMessage(label)}: ${intl.formatMessage(unit)}`}
                            aria-invalid={!!error}
                            aria-describedby={
                              error ? `${hoursKey}-error` : undefined
                            }
                          />
                        </div>
                        <span className="text-sm text-gray-300">
                          {intl.formatMessage(unit)}
                        </span>
                      </div>
                      {error && (
                        <p id={`${hoursKey}-error`} className="error">
                          {error}
                        </p>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="form-row">
              <label htmlFor="lidarrStagingPath" className="text-label">
                {intl.formatMessage(messages.lidarrStagingPath)}
                <span className="label-tip">
                  {intl.formatMessage(messages.lidarrStagingPathTip)}
                </span>
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <Field
                    id="lidarrStagingPath"
                    name="lidarrStagingPath"
                    type="text"
                    placeholder="/downloads/cratearr"
                    autoComplete="off"
                  />
                </div>
              </div>
            </div>
            <div className="form-row">
              <label htmlFor="rateLimitKbps" className="text-label">
                {intl.formatMessage(messages.rateLimit)}
                <span className="label-tip">
                  {intl.formatMessage(messages.rateLimitTip)}
                </span>
              </label>
              <div className="form-input-area">
                <div className="w-32">
                  <Field
                    type="text"
                    inputMode="numeric"
                    id="rateLimitKbps"
                    name="rateLimitKbps"
                    aria-invalid={
                      !!(touched.rateLimitKbps && errors.rateLimitKbps)
                    }
                  />
                </div>
                {touched.rateLimitKbps && errors.rateLimitKbps && (
                  <p className="error">{errors.rateLimitKbps}</p>
                )}
              </div>
            </div>
            <div className="actions">
              <div className="flex justify-end">
                <Button
                  buttonType="primary"
                  type="submit"
                  disabled={isSubmitting || !isValid}
                >
                  <ArrowDownOnSquareIcon />
                  <span>{intl.formatMessage(globalMessages.save)}</span>
                </Button>
              </div>
            </div>
          </Form>
        )}
      </Formik>
      {data.enabled ? (
        health ? (
          <HealthCard health={health} onCheck={check} checking={checking} />
        ) : (
          <LoadingSpinner />
        )
      ) : (
        <p className="mt-6 text-sm text-gray-400">
          {intl.formatMessage(messages.healthOff)}
        </p>
      )}
    </>
  );
};

export default SettingsFallback;
