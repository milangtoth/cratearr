// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestModal/SearchByNameModal/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import CachedImage from '@app/components/Common/CachedImage';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import Modal from '@app/components/Common/Modal';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type {
  MappingCandidate,
  MusicRequest,
  RequestMedia,
} from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { Transition } from '@headlessui/react';
import { MusicalNoteIcon } from '@heroicons/react/24/solid';
import axios from 'axios';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.RequestList.MappingModal', {
  title: 'Choose Match',
  explanation:
    'Lidarr identifies music by its MusicBrainz ID, and none could be found with certainty for {title}. Choose the right one, or enter its ID.',
  linked: 'Linked on MusicBrainz',
  nocandidates: 'Lidarr found nothing similar.',
  candidateserror: "The matches can't be loaded right now.",
  use: 'Use',
  artistid: 'MusicBrainz artist ID or link',
  albumid: 'MusicBrainz release group ID or link',
  search: 'Search on MusicBrainz',
  invalid: 'This is not a MusicBrainz ID.',
});

const uuid = /[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/i;

interface MatchProps {
  request: MusicRequest;
  media: RequestMedia;
  onChange: () => void;
}

const Match = ({ request, media, onChange }: MatchProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [text, setText] = useState('');
  const [isSaving, setIsSaving] = useState(false);
  const { data, error } = useSWR<MappingCandidate[]>(
    `/api/v1/request/${request.id}/candidates/${media.id}`,
    { revalidateOnFocus: false }
  );

  const isArtist = media.id === request.artist.id;
  const entered = text.match(uuid)?.[0];
  const search = new URLSearchParams({
    type: isArtist ? 'artist' : 'release_group',
    query: isArtist ? media.title : `${media.title} ${request.artist.title}`,
  });

  const save = async (mbid: string) => {
    setIsSaving(true);
    try {
      await axios.post(`/api/v1/request/${request.id}/mapping`, {
        mediaId: media.id,
        mbid,
      });
      onChange();
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <section className="mt-4">
      <p className="text-sm text-gray-300">
        {intl.formatMessage(messages.explanation, {
          title: <strong key="title">{media.title}</strong>,
        })}
      </p>
      <div className="mt-3 max-h-72 overflow-y-auto rounded-md border border-gray-700 bg-gray-900">
        {!data && !error && <LoadingSpinner />}
        {(error || data?.length === 0) && (
          <p className="p-4 text-sm text-gray-400">
            {intl.formatMessage(
              error ? messages.candidateserror : messages.nocandidates
            )}
          </p>
        )}
        <ul className="divide-y divide-gray-700">
          {data?.map((candidate) => {
            const details =
              'title' in candidate
                ? [
                    candidate.releaseDate?.slice(0, 4),
                    candidate.albumType,
                    ...candidate.secondaryTypes,
                    candidate.disambiguation,
                  ]
                : [
                    candidate.disambiguation,
                    candidate.linked && intl.formatMessage(messages.linked),
                  ];
            return (
              <li key={candidate.id} className="flex items-center px-4 py-2">
                <div className="relative h-10 w-10 flex-shrink-0 overflow-hidden rounded bg-gray-800">
                  {candidate.image ? (
                    <CachedImage
                      type="music"
                      src={candidate.image}
                      alt=""
                      style={{
                        width: '100%',
                        height: '100%',
                        objectFit: 'cover',
                      }}
                      fill
                    />
                  ) : (
                    <MusicalNoteIcon className="m-2.5 text-gray-600" />
                  )}
                </div>
                <div className="min-w-0 flex-1 px-3">
                  <div className="truncate text-sm font-medium text-gray-100">
                    {'title' in candidate ? candidate.title : candidate.name}
                  </div>
                  <div className="truncate text-xs text-gray-400">
                    {details.filter(Boolean).join(' · ')}
                  </div>
                </div>
                <Button
                  buttonSize="sm"
                  buttonType="primary"
                  disabled={isSaving}
                  onClick={() => save(candidate.id.replace('mbid:', ''))}
                >
                  {intl.formatMessage(messages.use)}
                </Button>
              </li>
            );
          })}
        </ul>
      </div>
      <form
        className="mt-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (entered) save(entered);
        }}
      >
        <label htmlFor={`mbid-${media.id}`} className="text-sm">
          {intl.formatMessage(isArtist ? messages.artistid : messages.albumid)}
        </label>
        <div className="mt-1 flex space-x-2">
          <input
            id={`mbid-${media.id}`}
            type="text"
            value={text}
            autoComplete="off"
            onChange={(e) => setText(e.target.value)}
          />
          <Button
            type="submit"
            buttonType="primary"
            disabled={isSaving || !entered}
          >
            {intl.formatMessage(messages.use)}
          </Button>
        </div>
        {text && !entered && (
          <p className="mt-1 text-sm text-red-400">
            {intl.formatMessage(messages.invalid)}
          </p>
        )}
        <a
          href={`https://musicbrainz.org/search?${search}`}
          target="_blank"
          rel="noreferrer"
          className="mt-2 inline-block text-sm text-indigo-400 hover:underline"
        >
          {intl.formatMessage(messages.search)}
        </a>
      </form>
    </section>
  );
};

interface MappingModalProps {
  show: boolean;
  request: MusicRequest;
  /** After each choice */
  onChange: () => void;
  onClose: () => void;
}

/** The artist first, because the albums are looked for among theirs. */
const MappingModal = ({
  show,
  request,
  onChange,
  onClose,
}: MappingModalProps) => {
  const intl = useIntl();
  const open = [request.artist, ...request.albums].find(
    (media) => media.needsMapping
  );

  return (
    <Transition
      as="div"
      enter="transition-opacity duration-300"
      enterFrom="opacity-0"
      enterTo="opacity-100"
      leave="transition-opacity duration-300"
      leaveFrom="opacity-100"
      leaveTo="opacity-0"
      show={show && !!open && request.fulfillmentState !== 'sent'}
    >
      <Modal
        title={intl.formatMessage(messages.title)}
        subTitle={request.artist.title}
        cancelText={intl.formatMessage(globalMessages.close)}
        onCancel={onClose}
      >
        {open && (
          <Match
            key={open.id}
            request={request}
            media={open}
            onChange={onChange}
          />
        )}
      </Modal>
    </Transition>
  );
};

export default MappingModal;
