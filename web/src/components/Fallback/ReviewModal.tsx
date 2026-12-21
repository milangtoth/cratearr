import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import Modal from '@app/components/Common/Modal';
import useFallbackActions from '@app/components/Fallback/useFallbackActions';
import globalMessages from '@app/i18n/globalMessages';
import type {
  FallbackCandidate,
  FallbackId,
  FallbackJobDetail,
  SourceTrack,
  WantedTrack,
} from '@app/types/fallback';
import defineMessages from '@app/utils/defineMessages';
import { Transition } from '@headlessui/react';
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  XCircleIcon,
} from '@heroicons/react/24/solid';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Fallback.ReviewModal', {
  title: 'Review Match',
  explanation:
    'Cratearr is not sure these are the right recordings for {album}. Compare them with the tracks you want, then download this match or reject it.',
  candidates: 'Matches',
  candidate: '{number}. {title} · {score}',
  source: 'Open source',
  byTrack: 'Put together track by track',
  summary:
    '{count, plural, one {# track} other {# tracks}} wanted. {missing, plural, =0 {None missing} one {# missing} other {# missing}}, {differing, plural, =0 {none different} one {# different} other {# different}}.',
  wanted: 'Wanted',
  found: 'Found',
  check: 'Check',
  notFound: 'Not found',
  ok: 'Looks right',
  missing: 'Missing',
  length: 'Length differs by {time}',
  weak: 'Weak match',
  score: 'Score {score}',
  notes: 'Notes',
  nocandidates: 'There is nothing to compare for this job.',
  loadError: "The matches can't be loaded right now.",
  download: 'Download this one',
  reject: 'Reject',
  useLink: 'Use a Link',
  yourLink: 'Your link',
  position: 'Paired by position',
  linkError: 'The last link did not work: {error}',
  explanationOver:
    'This job ended, but it still holds these matches. You can download one of them for {album}, or use a link to another album.',
});

/** `4:05` */
const formatTime = (seconds: number): string =>
  `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;

/** More than this many seconds off counts as a different recording. */
const LENGTH_TOLERANCE_S = 5;
const WEAK_SCORE = 0.7;

type Difference =
  | { kind: 'missing' }
  | { kind: 'length'; seconds: number }
  | { kind: 'weak' }
  | { kind: 'position' }
  | { kind: 'ok' };

export const compareTrack = (
  wanted: WantedTrack,
  found: SourceTrack | null
): Difference => {
  if (!found) return { kind: 'missing' };
  if (found.byPosition) return { kind: 'position' };
  if (wanted.durationS != null && found.durationS != null) {
    const seconds = found.durationS - wanted.durationS;
    if (Math.abs(seconds) > LENGTH_TOLERANCE_S)
      return { kind: 'length', seconds };
  }
  return found.score < WEAK_SCORE ? { kind: 'weak' } : { kind: 'ok' };
};

const TrackRow = ({
  wanted,
  found,
  showLink,
}: {
  wanted: WantedTrack;
  found: SourceTrack | null;
  showLink: boolean;
}) => {
  const intl = useIntl();
  const difference = compareTrack(wanted, found);
  const percent = (score: number) =>
    intl.formatNumber(score, { style: 'percent' });

  // An icon and words, so colour is not the only sign
  const sign = {
    ok: {
      icon: <CheckCircleIcon className="h-5 w-5 text-green-400" aria-hidden />,
      text: intl.formatMessage(messages.ok),
      style: 'text-green-300',
    },
    missing: {
      icon: <XCircleIcon className="h-5 w-5 text-red-400" aria-hidden />,
      text: intl.formatMessage(messages.missing),
      style: 'font-semibold text-red-300',
    },
    length: {
      icon: (
        <ExclamationTriangleIcon
          className="h-5 w-5 text-yellow-400"
          aria-hidden
        />
      ),
      text:
        difference.kind === 'length'
          ? intl.formatMessage(messages.length, {
              time: `${difference.seconds > 0 ? '+' : '−'}${formatTime(
                Math.abs(difference.seconds)
              )}`,
            })
          : '',
      style: 'font-semibold text-yellow-300',
    },
    position: {
      icon: (
        <ExclamationTriangleIcon
          className="h-5 w-5 text-yellow-400"
          aria-hidden
        />
      ),
      text: intl.formatMessage(messages.position),
      style: 'font-semibold text-yellow-300',
    },
    weak: {
      icon: (
        <ExclamationTriangleIcon
          className="h-5 w-5 text-yellow-400"
          aria-hidden
        />
      ),
      text: intl.formatMessage(messages.weak),
      style: 'font-semibold text-yellow-300',
    },
  }[difference.kind];

  return (
    <li
      className={`grid grid-cols-[2rem_1fr] gap-x-2 gap-y-1 px-3 py-2 text-sm sm:grid-cols-[2rem_1fr_1fr_11rem] ${
        difference.kind === 'missing' ? 'bg-red-900/20' : ''
      }`}
    >
      <span className="text-gray-500">{wanted.position}</span>
      <div className="min-w-0">
        <span className="sr-only">{intl.formatMessage(messages.wanted)}: </span>
        <span className="break-words text-gray-100">{wanted.title}</span>
        {wanted.durationS != null && (
          <span className="ml-2 text-gray-400">
            {formatTime(wanted.durationS)}
          </span>
        )}
      </div>
      <div className="col-start-2 min-w-0 sm:col-start-auto">
        <span className="sr-only">{intl.formatMessage(messages.found)}: </span>
        {found ? (
          <>
            <span className="break-words text-gray-200">
              {showLink ? (
                <a
                  href={found.url}
                  target="_blank"
                  rel="noreferrer"
                  className="text-indigo-300 hover:underline"
                >
                  {found.title}
                </a>
              ) : (
                found.title
              )}
            </span>
            {found.durationS != null && (
              <span className="ml-2 text-gray-400">
                {formatTime(found.durationS)}
              </span>
            )}
            <span className="ml-2 text-gray-400">
              {intl.formatMessage(messages.score, {
                score: percent(found.score),
              })}
            </span>
          </>
        ) : (
          <span className="italic text-gray-500">
            {intl.formatMessage(messages.notFound)}
          </span>
        )}
      </div>
      <div
        className={`col-start-2 flex items-start gap-1.5 sm:col-start-auto ${sign.style}`}
      >
        <span className="mt-px flex-shrink-0">{sign.icon}</span>
        <span>{sign.text}</span>
      </div>
    </li>
  );
};

const CandidateView = ({
  candidate,
  wanted,
}: {
  candidate: FallbackCandidate;
  wanted: WantedTrack[];
}) => {
  const intl = useIntl();
  const differences = wanted.map((track, index) =>
    compareTrack(track, candidate.tracks[index] ?? null)
  );
  const missing = differences.filter(({ kind }) => kind === 'missing').length;
  const differing = differences.filter(
    ({ kind }) => kind === 'length' || kind === 'weak' || kind === 'position'
  ).length;

  return (
    <div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="min-w-0 break-words font-semibold text-white">
          {candidate.title}
          <span className="font-normal text-gray-400">
            {' '}
            · {candidate.artist}
          </span>
        </span>
        <span className="text-gray-300">
          {intl.formatMessage(messages.score, {
            score: intl.formatNumber(candidate.score, { style: 'percent' }),
          })}
        </span>
        {candidate.fromLink && (
          <span className="rounded border border-indigo-400 px-1.5 text-xs text-indigo-200">
            {intl.formatMessage(messages.yourLink)}
          </span>
        )}
        {candidate.byTrack && (
          <span className="rounded border border-gray-500 px-1.5 text-xs text-gray-300">
            {intl.formatMessage(messages.byTrack)}
          </span>
        )}
        <a
          href={candidate.url}
          target="_blank"
          rel="noreferrer"
          className="text-indigo-300 hover:underline"
        >
          {intl.formatMessage(messages.source)}
        </a>
      </div>
      {candidate.notes.length > 0 && (
        <div className="mt-2 rounded border border-yellow-500/60 bg-yellow-400/10 p-2">
          <div className="flex items-center gap-1.5 text-yellow-200">
            <ExclamationTriangleIcon className="h-4 w-4" aria-hidden />
            <span className="font-semibold">
              {intl.formatMessage(messages.notes)}
            </span>
          </div>
          <ul className="mt-1 list-disc pl-6 text-gray-200">
            {candidate.notes.map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        </div>
      )}
      <p className="mt-3 text-gray-300">
        {intl.formatMessage(messages.summary, {
          count: wanted.length,
          missing,
          differing,
        })}
      </p>
      <div
        className="mt-1 hidden grid-cols-[2rem_1fr_1fr_11rem] gap-x-2 px-3 text-xs font-semibold uppercase text-gray-400 sm:grid"
        aria-hidden
      >
        <span>#</span>
        <span>{intl.formatMessage(messages.wanted)}</span>
        <span>{intl.formatMessage(messages.found)}</span>
        <span>{intl.formatMessage(messages.check)}</span>
      </div>
      <ol className="mt-1 max-h-96 divide-y divide-gray-700 overflow-y-auto rounded-md border border-gray-700 bg-gray-900">
        {wanted.map((track, index) => (
          <TrackRow
            key={`${track.disc}-${track.position}`}
            wanted={track}
            found={candidate.tracks[index] ?? null}
            showLink={candidate.byTrack}
          />
        ))}
      </ol>
    </div>
  );
};

interface ReviewModalProps {
  jobId: FallbackId;
  onClose: () => void;
  /** After the choice, to reload the list */
  onChange: () => void;
  /** Opens the dialog for a link, when none of the matches is right. */
  onUseLink: () => void;
}

/** The wanted tracks beside what a candidate offers, for a manager to accept or reject. */
const ReviewModal = ({
  jobId,
  onClose,
  onChange,
  onUseLink,
}: ReviewModalProps) => {
  const intl = useIntl();
  const [chosen, setChosen] = useState(0);
  const { data, error } = useSWR<FallbackJobDetail>(
    `/api/v1/fallback/${jobId}`,
    {
      revalidateOnFocus: false,
    }
  );
  const { running, run } = useFallbackActions(onChange);
  const candidate = data?.candidates[chosen];
  const over = data?.state === 'failed' || data?.state === 'cancelled';
  const canChange = data?.state === 'review' || over;

  const finish = async (action: 'accept' | 'cancel') => {
    const done = await run(
      jobId,
      action,
      action === 'accept' ? { candidate: chosen } : undefined
    );
    if (done) onClose();
  };

  return (
    <Transition
      as="div"
      appear
      enter="transition-opacity duration-300"
      enterFrom="opacity-0"
      enterTo="opacity-100"
      show
    >
      <Modal
        title={intl.formatMessage(messages.title)}
        subTitle={data && `${data.album.title} · ${data.artist.title}`}
        dialogClass="sm:!max-w-5xl"
        onCancel={onClose}
        cancelText={intl.formatMessage(globalMessages.close)}
        onOk={candidate ? () => finish('accept') : undefined}
        okText={intl.formatMessage(messages.download)}
        okDisabled={running !== null}
        onSecondary={
          candidate && data?.state === 'review'
            ? () => finish('cancel')
            : undefined
        }
        secondaryText={intl.formatMessage(messages.reject)}
        secondaryButtonType="danger"
        secondaryDisabled={running !== null}
        onTertiary={canChange ? onUseLink : undefined}
        tertiaryText={intl.formatMessage(messages.useLink)}
        tertiaryDisabled={running !== null}
      >
        {!data && !error && <LoadingSpinner />}
        {error && !data && <p>{intl.formatMessage(messages.loadError)}</p>}
        {data && (
          <>
            <p>
              {intl.formatMessage(
                over ? messages.explanationOver : messages.explanation,
                { album: <strong key="album">{data.album.title}</strong> }
              )}
            </p>
            {data.error && data.state === 'review' && (
              <p role="alert" className="mt-3 break-words text-red-400">
                {intl.formatMessage(messages.linkError, {
                  error: data.error,
                })}
              </p>
            )}
            {data.candidates.length === 0 && (
              <p className="mt-3">
                {intl.formatMessage(messages.nocandidates)}
              </p>
            )}
            {data.candidates.length > 1 && (
              <div
                role="group"
                aria-label={intl.formatMessage(messages.candidates)}
                className="mt-3 flex flex-col gap-2 sm:flex-row sm:flex-wrap"
              >
                {data.candidates.map((option, index) => (
                  <Button
                    key={option.url}
                    buttonType={index === chosen ? 'primary' : 'default'}
                    aria-pressed={index === chosen}
                    className="!whitespace-normal text-left"
                    onClick={() => setChosen(index)}
                  >
                    {option.fromLink &&
                      `${intl.formatMessage(messages.yourLink)}: `}
                    {intl.formatMessage(messages.candidate, {
                      number: index + 1,
                      title: option.title,
                      score: intl.formatNumber(option.score, {
                        style: 'percent',
                      }),
                    })}
                  </Button>
                ))}
              </div>
            )}
            {candidate && (
              <div className="mt-4">
                <CandidateView
                  key={chosen}
                  candidate={candidate}
                  wanted={data.wanted}
                />
              </div>
            )}
          </>
        )}
      </Modal>
    </Transition>
  );
};

export default ReviewModal;
