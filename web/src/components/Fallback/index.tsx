import Button from '@app/components/Common/Button';
import CachedImage from '@app/components/Common/CachedImage';
import Header from '@app/components/Common/Header';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import LinkModal from '@app/components/Fallback/LinkModal';
import ReviewModal from '@app/components/Fallback/ReviewModal';
import StateBadge, { ACTIVE_STATES } from '@app/components/Fallback/StateBadge';
import useFallbackActions from '@app/components/Fallback/useFallbackActions';
import useRouteGuard from '@app/hooks/useRouteGuard';
import useSettings from '@app/hooks/useSettings';
import { Permission } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type {
  FallbackCount,
  FallbackFilter,
  FallbackJob,
  FallbackPage,
  FallbackTrigger,
} from '@app/types/fallback';
import defineMessages from '@app/utils/defineMessages';
import {
  ArrowPathIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  EyeIcon,
  FunnelIcon,
  LinkIcon,
  MusicalNoteIcon,
  XMarkIcon,
} from '@heroicons/react/24/solid';
import Link from 'next/link';
import { useState } from 'react';
import { FormattedRelativeTime, useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Fallback', {
  fallback: 'Fallback',
  description:
    'Music that Lidarr could not get, fetched from YouTube instead. Matches Cratearr is unsure about wait here for you.',
  disabled: 'The fallback is off, or not available right now.',
  filter: 'Show',
  active: 'In Progress',
  review: 'Needs Review',
  done: 'Done',
  failed: 'Failed',
  review_action: 'Review',
  link: 'Use a Link',
  linkLabel: 'Use a link for {album}',
  matches: 'Show Matches',
  matchesLabel: 'Show the matches of {album}',
  reviewLabel: 'Review {album}',
  cancel: 'Cancel',
  cancelLabel: 'Cancel {album}',
  retryLabel: 'Retry {album}',
  tracks: '{done} of {total} tracks',
  score: 'Match {score}',
  standalone: 'Not in Lidarr',
  manual: 'Started by hand',
  unmapped: 'Started: no match found in time',
  unreachable: 'Started: Lidarr unreachable',
  notGrabbed: 'Started: Lidarr found nothing',
  updated: 'Updated',
  empty: 'Nothing here.',
  showAll: 'Show All',
  progress: 'Progress of {album}',
  counts: '{review} to review',
});

const PAGE_SIZE = 10;

const triggerMessages: Record<FallbackTrigger, typeof messages.manual> = {
  manual: messages.manual,
  unmapped: messages.unmapped,
  unreachable: messages.unreachable,
  notGrabbed: messages.notGrabbed,
};

const JobItem = ({
  job,
  onReview,
  onLink,
  reload,
}: {
  job: FallbackJob;
  onReview: () => void;
  onLink: () => void;
  reload: () => void;
}) => {
  const intl = useIntl();
  const { running, run } = useFallbackActions(reload);
  const percent = Math.round(Math.min(1, Math.max(0, job.progress)) * 100);
  const canCancel = job.state === 'review' || ACTIVE_STATES.includes(job.state);
  const canRetry = job.state === 'failed' || job.state === 'cancelled';
  const canLink = canRetry || job.state === 'review';
  const album = job.album.title;

  return (
    <div className="relative flex w-full flex-col gap-3 overflow-hidden rounded-xl bg-gray-800 p-4 text-gray-400 shadow-md ring-1 ring-gray-700 sm:flex-row sm:items-center">
      <div className="flex min-w-0 flex-1 items-center">
        <Link
          href={`/album/${job.album.musicId}`}
          className="relative aspect-square w-16 flex-shrink-0 overflow-hidden rounded-md bg-gray-900"
          tabIndex={-1}
          aria-hidden
        >
          {job.album.image ? (
            <CachedImage
              type="music"
              src={job.album.image}
              alt=""
              style={{ width: '100%', height: '100%', objectFit: 'cover' }}
              fill
            />
          ) : (
            <MusicalNoteIcon className="absolute inset-0 m-auto h-1/2 text-gray-600" />
          )}
        </Link>
        <div className="min-w-0 pl-3">
          <Link
            href={`/album/${job.album.musicId}`}
            className="block truncate text-lg font-bold text-white hover:underline"
          >
            {album}
          </Link>
          <Link
            href={`/artist/${job.artist.musicId}`}
            className="block truncate text-sm hover:underline"
          >
            {job.artist.title}
          </Link>
          <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1">
            <StateBadge state={job.state} />
            <span className="text-xs">
              {intl.formatMessage(triggerMessages[job.trigger])}
            </span>
          </div>
        </div>
      </div>
      <div className="flex min-w-0 flex-col gap-1 text-sm sm:w-64">
        {job.state === 'downloading' && (
          <>
            <div
              role="progressbar"
              aria-label={intl.formatMessage(messages.progress, { album })}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
              className="h-1 w-full overflow-hidden rounded-full bg-gray-700"
            >
              <div
                className="h-full bg-indigo-500"
                style={{ width: `${percent}%` }}
              />
            </div>
            <span>
              {intl.formatMessage(messages.tracks, {
                done: job.tracksDone,
                total: job.tracksTotal,
              })}{' '}
              · {percent}%
            </span>
          </>
        )}
        {job.score != null && (
          <span>
            {intl.formatMessage(messages.score, {
              score: intl.formatNumber(job.score, { style: 'percent' }),
            })}
            {job.codec &&
              ` · ${job.codec.toUpperCase()}${
                job.bitrateKbps ? `, ${job.bitrateKbps} kbps` : ''
              }`}
            {job.placement === 'standalone' &&
              ` · ${intl.formatMessage(messages.standalone)}`}
          </span>
        )}
        {job.error && (
          <p className="whitespace-normal break-words text-red-400">
            {job.error}
          </p>
        )}
        <span className="text-xs">
          {intl.formatMessage(messages.updated)}{' '}
          <FormattedRelativeTime
            value={Math.floor(
              (new Date(job.updatedAt).getTime() - Date.now()) / 1000
            )}
            updateIntervalInSeconds={10}
            numeric="auto"
          />
        </span>
      </div>
      <div className="flex flex-wrap gap-2 sm:w-36 sm:flex-col">
        {job.state === 'review' && (
          <Button
            buttonType="primary"
            className="w-full"
            aria-label={intl.formatMessage(messages.reviewLabel, { album })}
            onClick={onReview}
          >
            <EyeIcon />
            <span>{intl.formatMessage(messages.review_action)}</span>
          </Button>
        )}
        {canRetry && job.candidateCount > 0 && (
          <Button
            buttonType="default"
            className="w-full"
            aria-label={intl.formatMessage(messages.matchesLabel, { album })}
            onClick={onReview}
          >
            <EyeIcon />
            <span>{intl.formatMessage(messages.matches)}</span>
          </Button>
        )}
        {canLink && (
          <Button
            buttonType="default"
            className="w-full"
            aria-label={intl.formatMessage(messages.linkLabel, { album })}
            onClick={onLink}
          >
            <LinkIcon />
            <span>{intl.formatMessage(messages.link)}</span>
          </Button>
        )}
        {canRetry && (
          <Button
            buttonType="primary"
            className="w-full"
            disabled={running !== null}
            aria-label={intl.formatMessage(messages.retryLabel, { album })}
            onClick={() => run(job.id, 'retry')}
          >
            <ArrowPathIcon
              className={running === 'retry' ? 'animate-spin' : ''}
            />
            <span>{intl.formatMessage(globalMessages.retry)}</span>
          </Button>
        )}
        {canCancel && (
          <Button
            buttonType="danger"
            className="w-full"
            disabled={running !== null}
            aria-label={intl.formatMessage(messages.cancelLabel, { album })}
            onClick={() => run(job.id, 'cancel')}
          >
            <XMarkIcon />
            <span>{intl.formatMessage(messages.cancel)}</span>
          </Button>
        )}
      </div>
    </div>
  );
};

const FILTERS: FallbackFilter[] = ['all', 'active', 'review', 'done', 'failed'];

const Fallback = () => {
  useRouteGuard(Permission.MANAGE_REQUESTS);
  const intl = useIntl();
  const { currentSettings } = useSettings();
  const [filter, setFilter] = useState<FallbackFilter>('all');
  const [page, setPage] = useState(1);
  const [open, setOpen] = useState<{
    job: FallbackJob;
    mode: 'review' | 'link';
  } | null>(null);
  const enabled = currentSettings.fallbackEnabled;

  const { data, error, mutate } = useSWR<FallbackPage>(
    enabled
      ? `/api/v1/fallback?filter=${filter}&take=${PAGE_SIZE}&skip=${
          (page - 1) * PAGE_SIZE
        }`
      : null,
    {
      refreshInterval: (current) =>
        current?.results.some(({ state }) => ACTIVE_STATES.includes(state))
          ? 5000
          : 0,
    }
  );
  const { data: count } = useSWR<FallbackCount>(
    enabled ? '/api/v1/fallback/count' : null
  );

  const filterNames: Record<FallbackFilter, string> = {
    all: intl.formatMessage(globalMessages.all),
    active: intl.formatMessage(messages.active),
    review: intl.formatMessage(messages.review),
    done: intl.formatMessage(messages.done),
    failed: intl.formatMessage(messages.failed),
  };

  const title = intl.formatMessage(messages.fallback);

  if (!enabled) {
    return (
      <>
        <PageTitle title={title} />
        <Header>{title}</Header>
        <p className="mt-4 text-gray-400">
          {intl.formatMessage(messages.disabled)}
        </p>
      </>
    );
  }
  if (!data && !error) return <LoadingSpinner />;

  const results = data?.results ?? [];
  const pages = data?.pageInfo.pages ?? 1;

  return (
    <>
      <PageTitle title={title} />
      {open?.mode === 'review' && (
        <ReviewModal
          jobId={open.job.id}
          onClose={() => setOpen(null)}
          onChange={() => mutate()}
          onUseLink={() => setOpen({ job: open.job, mode: 'link' })}
        />
      )}
      {open?.mode === 'link' && (
        <LinkModal
          jobId={open.job.id}
          album={open.job.album.title}
          onClose={() => setOpen(null)}
          onChange={() => mutate()}
          onReady={() => setOpen({ job: open.job, mode: 'review' })}
        />
      )}
      <div className="mb-4 flex flex-col justify-between lg:flex-row lg:items-end">
        <Header
          subtext={
            count && count.review > 0
              ? intl.formatMessage(messages.counts, { review: count.review })
              : undefined
          }
        >
          {title}
        </Header>
        <div className="mt-2 flex flex-grow lg:flex-grow-0">
          <span className="inline-flex cursor-default items-center rounded-l-md border border-r-0 border-gray-500 bg-gray-800 px-3 text-sm text-gray-100">
            <FunnelIcon className="h-6 w-6" aria-hidden />
          </span>
          <label htmlFor="fallback-filter" className="sr-only">
            {intl.formatMessage(messages.filter)}
          </label>
          <select
            id="fallback-filter"
            value={filter}
            onChange={(e) => {
              setFilter(e.target.value as FallbackFilter);
              setPage(1);
            }}
            className="rounded-r-only"
          >
            {FILTERS.map((name) => (
              <option key={name} value={name}>
                {filterNames[name]}
              </option>
            ))}
          </select>
        </div>
      </div>
      <p className="mb-2 max-w-3xl text-sm text-gray-400">
        {intl.formatMessage(messages.description)}
      </p>

      <div aria-live="polite">
        {results.map((job) => (
          <div className="py-2" key={job.id}>
            <JobItem
              job={job}
              reload={() => mutate()}
              onReview={() => setOpen({ job, mode: 'review' })}
              onLink={() => setOpen({ job, mode: 'link' })}
            />
          </div>
        ))}
      </div>

      {results.length === 0 && (
        <div className="flex w-full flex-col items-center justify-center py-24 text-white">
          <span className="text-2xl text-gray-400">
            {intl.formatMessage(messages.empty)}
          </span>
          {filter !== 'all' && (
            <div className="mt-4">
              <Button buttonType="primary" onClick={() => setFilter('all')}>
                {intl.formatMessage(messages.showAll)}
              </Button>
            </div>
          )}
        </div>
      )}
      {pages > 1 && (
        <nav
          className="mt-3 flex justify-center space-x-2 sm:justify-end"
          aria-label="Pagination"
        >
          <Button disabled={page <= 1} onClick={() => setPage(page - 1)}>
            <ChevronLeftIcon />
            <span>{intl.formatMessage(globalMessages.previous)}</span>
          </Button>
          <Button disabled={page >= pages} onClick={() => setPage(page + 1)}>
            <span>{intl.formatMessage(globalMessages.next)}</span>
            <ChevronRightIcon />
          </Button>
        </nav>
      )}
    </>
  );
};

export default Fallback;
