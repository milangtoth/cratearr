import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { MusicRequest } from '@app/types/request';
import axios from 'axios';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import { mutate } from 'swr';

type Action = 'approve' | 'decline' | 'retry' | 'delete';

/** Approve, decline, retry or delete a request, then `reload`. */
const useRequestActions = (request: MusicRequest, reload: () => void) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [running, setRunning] = useState<Action | null>(null);

  const run = async (action: Action) => {
    setRunning(action);
    const url = `/api/v1/request/${request.id}`;
    try {
      await (action === 'delete'
        ? axios.delete(url)
        : axios.post(`${url}/${action}`));
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
    } finally {
      setRunning(null);
      reload();
      mutate('/api/v1/request/count');
    }
  };

  return { running, run };
};

export default useRequestActions;
