import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { FallbackId } from '@app/types/fallback';
import axios from 'axios';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import { mutate } from 'swr';

type Action = 'accept' | 'cancel' | 'retry';

/** Accept a candidate, cancel (or reject) a job, or retry it. True if it worked. */
const useFallbackActions = (reload: () => void) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [running, setRunning] = useState<Action | null>(null);

  const run = async (
    id: FallbackId,
    action: Action,
    body?: { candidate: number }
  ): Promise<boolean> => {
    setRunning(action);
    try {
      await axios.post(`/api/v1/fallback/${id}/${action}`, body);
      return true;
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
      return false;
    } finally {
      setRunning(null);
      reload();
      mutate('/api/v1/fallback/count');
    }
  };

  return { running, run };
};

export default useFallbackActions;
