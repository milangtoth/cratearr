import Modal from '@app/components/Common/Modal';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { MusicRequest, RequestMedia } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { Transition } from '@headlessui/react';
import axios from 'axios';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import { mutate } from 'swr';

const messages = defineMessages('components.RequestList.FallbackConfirm', {
  title: 'Fetch via Fallback?',
  text: 'Cratearr will look for {album} by {artist} on YouTube and download it. The audio is lossy. Lidarr keeps looking too.',
  fetch: 'Fetch',
  fetching: 'Fetching…',
  started: 'Looking for {album}.',
});

interface FallbackConfirmProps {
  request: MusicRequest;
  album: RequestMedia;
  onClose: () => void;
  onDone: () => void;
}

/** Asks first, because a download from YouTube is not a small thing. */
const FallbackConfirm = ({
  request,
  album,
  onClose,
  onDone,
}: FallbackConfirmProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [isSending, setIsSending] = useState(false);

  const send = async () => {
    setIsSending(true);
    try {
      await axios.post(`/api/v1/request/${request.id}/fallback`, {
        albumIds: [album.id],
      });
      addToast(intl.formatMessage(messages.started, { album: album.title }), {
        appearance: 'success',
        autoDismiss: true,
      });
      mutate('/api/v1/fallback/count');
      onDone();
      onClose();
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
      setIsSending(false);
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
        onCancel={onClose}
        onOk={send}
        okDisabled={isSending}
        okText={intl.formatMessage(
          isSending ? messages.fetching : messages.fetch
        )}
      >
        {intl.formatMessage(messages.text, {
          album: <strong key="album">{album.title}</strong>,
          artist: request.artist.title,
        })}
      </Modal>
    </Transition>
  );
};

export default FallbackConfirm;
