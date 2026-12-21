import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import Modal from '@app/components/Common/Modal';
import globalMessages from '@app/i18n/globalMessages';
import type { FallbackId, FallbackJobDetail } from '@app/types/fallback';
import defineMessages from '@app/utils/defineMessages';
import { Transition } from '@headlessui/react';
import axios from 'axios';
import type { FormEvent } from 'react';
import { useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR, { mutate } from 'swr';

const messages = defineMessages('components.Fallback.LinkModal', {
  title: 'Use a Link',
  field: 'YouTube link',
  hint: 'An album or playlist from YouTube Music or YouTube, or a single song. Mixes and private lists do not work.',
  placeholder: 'https://music.youtube.com/playlist?list=…',
  submit: 'Use this link',
  waiting:
    'Reading the link and comparing its tracks with {album}. This can take a minute. You can close this window; the job will wait under Needs Review.',
  failed: 'The link did not give a match.',
  empty: 'Paste a link first.',
});

interface LinkModalProps {
  jobId: FallbackId;
  album: string;
  onClose: () => void;
  /** The link's match is there: show it. */
  onReady: () => void;
  /** After every change, to reload the list */
  onChange: () => void;
}

/** One field for a link; after sending, it waits for the match. */
const LinkModal = ({
  jobId,
  album,
  onClose,
  onReady,
  onChange,
}: LinkModalProps) => {
  const intl = useIntl();
  const [url, setUrl] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [waiting, setWaiting] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const key = `/api/v1/fallback/${jobId}`;

  const { data } = useSWR<FallbackJobDetail>(waiting ? key : null, {
    refreshInterval: (job) => (job && job.state !== 'matching' ? 0 : 1500),
    revalidateOnFocus: false,
  });

  useEffect(() => {
    if (!waiting || !data || data.state === 'matching') return;
    onChange();
    if (data.state === 'review' && data.candidates[0]?.fromLink) {
      onReady();
      return;
    }
    // The link gave nothing: say why, at the field, and let them try again
    setWaiting(false);
    setError(data.error || intl.formatMessage(messages.failed));
  }, [waiting, data, intl, onChange, onReady]);

  useEffect(() => {
    if (!waiting) input.current?.focus();
  }, [waiting]);

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    if (sending || waiting) return;
    if (!url.trim()) {
      setError(intl.formatMessage(messages.empty));
      return;
    }
    setSending(true);
    setError(null);
    try {
      const answer = await axios.post<FallbackJobDetail>(
        `/api/v1/fallback/${jobId}/link`,
        { url: url.trim() }
      );
      await mutate(key, answer.data, false);
      setWaiting(true);
      onChange();
      mutate('/api/v1/fallback/count');
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      setError(message || intl.formatMessage(globalMessages.error));
    } finally {
      setSending(false);
    }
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
        subTitle={album}
        onCancel={onClose}
        cancelText={intl.formatMessage(globalMessages.close)}
        onOk={waiting ? undefined : () => submit()}
        okText={intl.formatMessage(messages.submit)}
        okDisabled={sending}
      >
        {waiting ? (
          <div role="status" className="flex flex-col items-center gap-3 py-2">
            <LoadingSpinner />
            <p className="text-center">
              {intl.formatMessage(messages.waiting, { album })}
            </p>
          </div>
        ) : (
          <form onSubmit={submit} noValidate>
            <label
              htmlFor="fallback-link"
              className="block text-sm font-medium text-gray-200"
            >
              {intl.formatMessage(messages.field)}
            </label>
            <input
              ref={input}
              id="fallback-link"
              type="text"
              inputMode="url"
              autoComplete="off"
              autoCapitalize="none"
              spellCheck={false}
              value={url}
              placeholder={intl.formatMessage(messages.placeholder)}
              aria-invalid={error ? true : undefined}
              aria-describedby={
                error
                  ? 'fallback-link-hint fallback-link-error'
                  : 'fallback-link-hint'
              }
              onChange={(e) => setUrl(e.target.value)}
              className="mt-1 w-full"
            />
            <p id="fallback-link-hint" className="mt-1 text-xs text-gray-400">
              {intl.formatMessage(messages.hint)}
            </p>
            {error && (
              <p
                id="fallback-link-error"
                role="alert"
                className="mt-2 break-words text-sm text-red-400"
              >
                {error}
              </p>
            )}
            {/* So Enter sends the form */}
            <button
              type="submit"
              className="hidden"
              tabIndex={-1}
              aria-hidden
            />
          </form>
        )}
      </Modal>
    </Transition>
  );
};

export default LinkModal;
