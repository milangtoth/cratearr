// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Settings/SettingsJobsCache/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Spinner from '@app/assets/spinner.svg';
import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { CacheStats, Job } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { formatBytes } from '@app/utils/numberHelpers';
import { PlayIcon, TrashIcon } from '@heroicons/react/24/outline';
import axios from 'axios';
import { useState } from 'react';
import type { IntlShape, MessageDescriptor } from 'react-intl';
import { FormattedRelativeTime, useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Settings.SettingsJobsCache', {
  jobsandcache: 'Jobs & Cache',
  jobs: 'Jobs',
  jobsDescription:
    'Cratearr keeps its library, downloads and caches up to date with these jobs. You can start one now; that does not change its schedule.',
  jobserror: "The jobs can't be loaded right now.",
  schedule: 'Schedule',
  everyMinute: 'Every minute',
  everyMinutes: 'Every {count} minutes',
  dailyAt: 'Daily at {time} UTC',
  nextexecution: 'Next run',
  lastexecution: 'Last run',
  never: 'Never',
  lasterror: 'Last error',
  running: 'Running',
  runnow: 'Run Now',
  jobstarted: '{jobname} started.',
  jobfailed: "{jobname} couldn't be started.",
  unknownJob: 'Unknown Job',
  'lidarr-scan': 'Lidarr Library Scan',
  'lidarr-recent-sync': 'Lidarr Recent Changes',
  'download-sync': 'Download Sync',
  'availability-sync': 'Availability Sync',
  'cache-clean-up': 'Cache Clean-Up',
  cache: 'Cache',
  cacheDescription:
    'Cratearr keeps answers from music sources and pictures, to be quick and to spare them. Flushing one only means it is fetched again when needed.',
  cacheerror: "The caches can't be loaded right now.",
  cachename: 'Name',
  cacheentries: 'Entries',
  cachesize: 'Size',
  flushcache: 'Flush',
  cacheflushed: '{cachename} flushed.',
  cacheflushfailed: "{cachename} couldn't be flushed.",
  imagecache: 'Images',
  entries: '{count, plural, one {# entry} other {# entries}}, {size}',
  files: '{count, plural, one {# file} other {# files}}, {size}',
});

// The API sends cron strings in UTC, seconds first, such as "0 0 3 * * *".
const scheduleText = (intl: IntlShape, schedule: string): string => {
  const [second, minute, hour, day, month, weekday] = schedule.split(' ');
  if (second !== '0' || weekday === undefined) return schedule;
  if ([day, month, weekday].some((field) => field !== '*')) return schedule;
  if (minute === '*' && hour === '*') {
    return intl.formatMessage(messages.everyMinute);
  }
  const every = /^\*\/(\d+)$/.exec(minute ?? '');
  if (every && hour === '*') {
    const count = Number(every[1]);
    return count === 1
      ? intl.formatMessage(messages.everyMinute)
      : intl.formatMessage(messages.everyMinutes, { count });
  }
  if (/^\d+$/.test(minute ?? '') && /^\d+$/.test(hour ?? '')) {
    const time = `${(hour ?? '').padStart(2, '0')}:${(minute ?? '').padStart(2, '0')}`;
    return intl.formatMessage(messages.dailyAt, { time });
  }
  return schedule;
};

const RelativeTime = ({ date }: { date: string }) => (
  <FormattedRelativeTime
    value={Math.floor((new Date(date).getTime() - Date.now()) / 1000)}
    updateIntervalInSeconds={1}
    numeric="auto"
  />
);

const SettingsJobs = () => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [starting, setStarting] = useState<string | null>(null);
  const [flushing, setFlushing] = useState<string | null>(null);
  const {
    data: jobs,
    error: jobsError,
    mutate: reloadJobs,
  } = useSWR<Job[]>('/api/v1/settings/jobs', { refreshInterval: 5000 });
  const {
    data: cache,
    error: cacheError,
    mutate: reloadCache,
  } = useSWR<CacheStats>('/api/v1/settings/cache', { refreshInterval: 10000 });

  const jobName = (job: Job) =>
    ((messages as Record<string, MessageDescriptor>)[job.id] &&
      intl.formatMessage(
        (messages as Record<string, MessageDescriptor>)[job.id]
      )) ||
    job.name ||
    intl.formatMessage(messages.unknownJob);

  const runJob = async (job: Job) => {
    setStarting(job.id);
    try {
      await axios.post(`/api/v1/settings/jobs/${job.id}/run`);
      addToast(
        intl.formatMessage(messages.jobstarted, { jobname: jobName(job) }),
        {
          appearance: 'success',
          autoDismiss: true,
        }
      );
    } catch {
      addToast(
        intl.formatMessage(messages.jobfailed, { jobname: jobName(job) }),
        {
          appearance: 'error',
          autoDismiss: true,
        }
      );
    } finally {
      setStarting(null);
      reloadJobs();
    }
  };

  const flush = async (id: string, name: string) => {
    setFlushing(id);
    try {
      await axios.post(`/api/v1/settings/cache/${id}/flush`);
      addToast(intl.formatMessage(messages.cacheflushed, { cachename: name }), {
        appearance: 'success',
        autoDismiss: true,
      });
    } catch {
      addToast(
        intl.formatMessage(messages.cacheflushfailed, { cachename: name }),
        { appearance: 'error', autoDismiss: true }
      );
    } finally {
      setFlushing(null);
      reloadCache();
    }
  };

  const caches = cache
    ? [
        ...cache.providers.map(({ id, name, entries, bytes }) => ({
          id,
          name,
          detail: intl.formatMessage(messages.entries, {
            count: entries,
            size: formatBytes(bytes),
          }),
        })),
        {
          id: 'images',
          name: intl.formatMessage(messages.imagecache),
          detail: intl.formatMessage(messages.files, {
            count: cache.images.files,
            size: formatBytes(cache.images.bytes),
          }),
        },
      ]
    : [];

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.jobsandcache),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">{intl.formatMessage(messages.jobs)}</h3>
        <p className="description">
          {intl.formatMessage(messages.jobsDescription)}
        </p>
      </div>
      <div className="section">
        {!jobs && !jobsError && <LoadingSpinner />}
        {jobsError && !jobs && (
          <p className="text-gray-400">
            {intl.formatMessage(messages.jobserror)}
          </p>
        )}
        <ul className="divide-y divide-gray-700 overflow-hidden rounded-lg bg-gray-800 shadow ring-1 ring-gray-700">
          {jobs?.map((job) => (
            <li
              key={job.id}
              className="flex flex-col gap-3 p-4 sm:flex-row sm:items-start sm:justify-between"
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center text-white">
                  <h4 className="font-semibold">{jobName(job)}</h4>
                  {job.running && (
                    <>
                      <Spinner className="ml-2 h-5 w-5" aria-hidden="true" />
                      <span className="sr-only">
                        {intl.formatMessage(messages.running)}
                      </span>
                    </>
                  )}
                </div>
                <dl className="mt-1 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm text-gray-300">
                  <dt className="text-gray-500">
                    {intl.formatMessage(messages.schedule)}
                  </dt>
                  <dd className="break-words">
                    {scheduleText(intl, job.schedule)}
                  </dd>
                  <dt className="text-gray-500">
                    {intl.formatMessage(messages.nextexecution)}
                  </dt>
                  <dd>
                    {job.nextExecutionTime ? (
                      <RelativeTime date={job.nextExecutionTime} />
                    ) : (
                      '–'
                    )}
                  </dd>
                  <dt className="text-gray-500">
                    {intl.formatMessage(messages.lastexecution)}
                  </dt>
                  <dd>
                    {job.lastExecutionTime ? (
                      <RelativeTime date={job.lastExecutionTime} />
                    ) : (
                      intl.formatMessage(messages.never)
                    )}
                  </dd>
                </dl>
                {job.lastError && (
                  <p className="mt-2 break-words text-sm text-red-400">
                    <span className="font-semibold">
                      {intl.formatMessage(messages.lasterror)}:
                    </span>{' '}
                    {job.lastError}
                  </p>
                )}
              </div>
              <Button
                buttonType="primary"
                className="w-full sm:w-auto"
                disabled={job.running || starting === job.id}
                onClick={() => runJob(job)}
              >
                <PlayIcon />
                <span>{intl.formatMessage(messages.runnow)}</span>
              </Button>
            </li>
          ))}
        </ul>
      </div>
      <div className="mt-10">
        <h3 className="heading">{intl.formatMessage(messages.cache)}</h3>
        <p className="description">
          {intl.formatMessage(messages.cacheDescription)}
        </p>
      </div>
      <div className="section">
        {!cache && !cacheError && <LoadingSpinner />}
        {cacheError && !cache && (
          <p className="text-gray-400">
            {intl.formatMessage(messages.cacheerror)}
          </p>
        )}
        <ul className="divide-y divide-gray-700 overflow-hidden rounded-lg bg-gray-800 shadow ring-1 ring-gray-700">
          {caches.map(({ id, name, detail }) => (
            <li
              key={id}
              className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between"
            >
              <div className="min-w-0 flex-1">
                <h4 className="font-semibold text-white">{name}</h4>
                <p className="text-sm text-gray-300">{detail}</p>
              </div>
              <Button
                buttonType="danger"
                className="w-full sm:w-auto"
                disabled={flushing === id}
                onClick={() => flush(id, name)}
                aria-label={`${intl.formatMessage(messages.flushcache)}: ${name}`}
              >
                <TrashIcon />
                <span>{intl.formatMessage(messages.flushcache)}</span>
              </Button>
            </li>
          ))}
        </ul>
      </div>
    </>
  );
};

export default SettingsJobs;
