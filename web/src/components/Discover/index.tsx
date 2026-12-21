// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import PageTitle from '@app/components/Common/PageTitle';
import CreateSlider from '@app/components/Discover/CreateSlider';
import DiscoverModal from '@app/components/Discover/DiscoverModal';
import DiscoverSliderEdit from '@app/components/Discover/DiscoverSliderEdit';
import SliderFor from '@app/components/Discover/SliderFor';
import { sliderTitle } from '@app/components/Discover/constants';
import {
  differs,
  loadDraft,
  merge,
  moveBy,
  moveNextTo,
  saveDraft,
  toggle,
} from '@app/components/Discover/sliderList';
import useToasts from '@app/hooks/useToasts';
import { Permission, useUser } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type { DiscoverSlider } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import {
  ArrowDownOnSquareIcon,
  ArrowPathIcon,
  ArrowUturnLeftIcon,
  PencilIcon,
  PlusIcon,
} from '@heroicons/react/24/solid';
import axios from 'axios';
import { useEffect, useRef, useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Discover', {
  discover: 'Discover',
  resettodefault: 'Reset to Default',
  resettitle: 'Reset Discover?',
  resetwarning:
    'This puts the sliders back in their default order, switches them all on and deletes your custom sliders. Changes you have not saved are lost.',
  updatesuccess: 'Saved the Discover settings.',
  updatefailed: 'Something went wrong saving the Discover settings.',
  resetsuccess: 'Reset the Discover settings.',
  resetfailed: 'Something went wrong resetting the Discover settings.',
  customizediscover: 'Customize Discover',
  stopediting: 'Stop Editing',
  createnewslider: 'Create New Slider',
  customizenote:
    'Drag the sliders, use their arrow buttons or press the up and down arrow keys on a handle to change the order. Creating, editing and deleting a slider takes effect at once; the order and what is switched on take effect when you save.',
  unsavedtitle: 'Unsaved changes',
  unsavedtext: 'You changed the order or visibility of sliders. Save them?',
  discard: 'Discard',
  keepediting: 'Keep Editing',
  restored: 'Your unsaved changes are back. Save them or discard them.',
  moved: '{title} moved to position {position} of {count}.',
  unavailable: 'Discover is not available yet.',
});

const Discover = () => {
  const intl = useIntl();
  const { hasPermission } = useUser();
  const { addToast } = useToasts();
  const {
    data: serverList,
    error,
    mutate,
  } = useSWR<DiscoverSlider[]>('/api/v1/settings/discover');
  const isAdmin = hasPermission(Permission.ADMIN);
  // The arrangement being edited; `null` when not customizing
  const [draft, setDraft] = useState<DiscoverSlider[] | null>(null);
  const [restored, setRestored] = useState(false);
  const [showCreate, setShowCreate] = useState(false);
  const [modal, setModal] = useState<'reset' | 'unsaved' | null>(null);
  const [announcement, setAnnouncement] = useState('');
  const [saving, setSaving] = useState(false);
  const focusAfter = useRef<{ id: number; part: string } | null>(null);
  const checkedDraft = useRef(false);

  const isEditing = draft !== null;
  const changed = !!draft && !!serverList && differs(draft, serverList);

  // Come back to unsaved changes after leaving the page
  useEffect(() => {
    if (serverList && isAdmin && !checkedDraft.current) {
      checkedDraft.current = true;
      const stored = loadDraft(serverList);
      if (stored) {
        setDraft(stored);
        setRestored(true);
      }
    }
  }, [serverList, isAdmin]);

  useEffect(() => {
    if (checkedDraft.current) {
      saveDraft(changed ? draft : null);
    }
  }, [changed, draft]);

  useEffect(() => {
    if (!changed) {
      return;
    }
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [changed]);

  // Keep the focus on what was moved
  useEffect(() => {
    const target = focusAfter.current;
    if (!target) {
      return;
    }
    focusAfter.current = null;
    const card = document.querySelector(`[data-slider-id="${target.id}"]`);
    const button = card?.querySelector<HTMLElement>(
      `[data-part="${target.part}"]:not(:disabled)`
    );
    (
      button ?? card?.querySelector<HTMLElement>('[data-part="handle"]')
    )?.focus();
  }, [draft]);

  const startEditing = () => serverList && setDraft(serverList);

  const stopEditing = () => {
    setDraft(null);
    setRestored(false);
    setShowCreate(false);
    setModal(null);
  };

  const save = async () => {
    if (!draft) {
      return;
    }
    setSaving(true);
    try {
      await axios.post('/api/v1/settings/discover', draft);
      addToast(intl.formatMessage(messages.updatesuccess), {
        appearance: 'success',
        autoDismiss: true,
      });
      await mutate();
      stopEditing();
    } catch {
      addToast(intl.formatMessage(messages.updatefailed), {
        appearance: 'error',
        autoDismiss: true,
      });
    } finally {
      setSaving(false);
    }
  };

  const reset = async () => {
    setModal(null);
    try {
      await axios.post('/api/v1/settings/discover/reset');
      addToast(intl.formatMessage(messages.resetsuccess), {
        appearance: 'success',
        autoDismiss: true,
      });
      await mutate();
      stopEditing();
    } catch {
      addToast(intl.formatMessage(messages.resetfailed), {
        appearance: 'error',
        autoDismiss: true,
      });
    }
  };

  /** After the server created, changed or deleted a slider, without losing the arrangement */
  const reload = async () => {
    const fresh = await mutate();
    if (fresh) {
      setDraft((current) => (current ? merge(current, fresh) : current));
    }
  };

  const move = (
    slider: DiscoverSlider,
    part: 'handle' | 'up' | 'down',
    step: -1 | 1
  ) => {
    if (!draft) {
      return;
    }
    const next = moveBy(draft, slider.id, step);
    if (next === draft) {
      return;
    }
    focusAfter.current = { id: slider.id, part };
    setDraft(next);
    setAnnouncement(
      intl.formatMessage(messages.moved, {
        title: sliderTitle(intl, slider),
        position: next.findIndex((item) => item.id === slider.id) + 1,
        count: next.length,
      })
    );
  };

  if (!serverList && !error) {
    return <LoadingSpinner />;
  }

  if (!serverList) {
    return (
      <>
        <PageTitle title={intl.formatMessage(messages.discover)} />
        <p className="mt-16 text-center text-gray-400">
          {intl.formatMessage(messages.unavailable)}
        </p>
      </>
    );
  }

  return (
    <>
      <PageTitle title={intl.formatMessage(messages.discover)} />
      <h1 className="sr-only">{intl.formatMessage(messages.discover)}</h1>
      {isAdmin && !isEditing && (
        <button
          type="button"
          onClick={startEditing}
          data-testid="discover-start-editing"
          aria-label={intl.formatMessage(messages.customizediscover)}
          title={intl.formatMessage(messages.customizediscover)}
          className="absolute-bottom-shift fixed right-6 z-50 h-12 w-12 rounded-full border-2 border-gray-600 bg-gray-700/90 p-3 text-gray-400 shadow transition-all hover:bg-gray-700 sm:bottom-8"
        >
          <PencilIcon className="h-full w-full" />
        </button>
      )}
      {isAdmin && isEditing && (
        <>
          <div role="status" aria-live="polite" className="sr-only">
            {announcement}
          </div>
          <div className="my-6 rounded-lg bg-gray-800">
            <p className="p-4 text-sm text-gray-400">
              {intl.formatMessage(messages.customizenote)}
            </p>
            {restored && (
              <p className="px-4 pb-4 text-sm font-semibold text-yellow-400">
                {intl.formatMessage(messages.restored)}
              </p>
            )}
            <div className="border-t border-gray-700 p-4">
              <button
                type="button"
                className="flex items-center space-x-2 text-lg font-semibold text-gray-300 hover:text-white"
                aria-expanded={showCreate}
                aria-controls="create-slider"
                onClick={() => setShowCreate(!showCreate)}
              >
                <PlusIcon className="w-6" />
                <span data-testid="create-slider-header">
                  {intl.formatMessage(messages.createnewslider)}
                </span>
              </button>
              {showCreate && (
                <div id="create-slider" className="mt-4">
                  <CreateSlider
                    onDone={() => {
                      setShowCreate(false);
                      reload();
                    }}
                  />
                </div>
              )}
            </div>
          </div>
          <div className="safe-shift-edit-menu fixed left-0 right-0 z-50 flex flex-wrap items-center justify-end gap-2 border-t border-gray-700 bg-gray-800/80 p-4 backdrop-blur sm:bottom-0 sm:flex-nowrap sm:gap-3">
            <Button
              buttonType="default"
              onClick={() => (changed ? setModal('unsaved') : stopEditing())}
              className="min-w-0 flex-1 sm:flex-none"
            >
              <ArrowUturnLeftIcon />
              <span>{intl.formatMessage(messages.stopediting)}</span>
            </Button>
            <Button
              buttonType="danger"
              onClick={() => setModal('reset')}
              className="min-w-0 flex-1 sm:flex-none"
            >
              <ArrowPathIcon />
              <span>{intl.formatMessage(messages.resettodefault)}</span>
            </Button>
            <Button
              buttonType="primary"
              disabled={!changed || saving}
              onClick={save}
              data-testid="discover-customize-submit"
              className="basis-full sm:basis-auto"
            >
              <ArrowDownOnSquareIcon />
              <span>{intl.formatMessage(globalMessages.save)}</span>
            </Button>
          </div>
          {modal === 'reset' && (
            <DiscoverModal
              title={intl.formatMessage(messages.resettitle)}
              onCancel={() => setModal(null)}
              onOk={reset}
              okText={intl.formatMessage(messages.resettodefault)}
              okButtonType="danger"
            >
              {intl.formatMessage(messages.resetwarning)}
            </DiscoverModal>
          )}
          {modal === 'unsaved' && (
            <DiscoverModal
              title={intl.formatMessage(messages.unsavedtitle)}
              onCancel={() => setModal(null)}
              cancelText={intl.formatMessage(messages.keepediting)}
              onOk={save}
              okText={intl.formatMessage(globalMessages.save)}
              onSecondary={stopEditing}
              secondaryText={intl.formatMessage(messages.discard)}
              secondaryButtonType="danger"
            >
              {intl.formatMessage(messages.unsavedtext)}
            </DiscoverModal>
          )}
        </>
      )}
      {draft
        ? draft.map((slider, index) => (
            <DiscoverSliderEdit
              key={slider.id}
              slider={slider}
              isFirst={index === 0}
              isLast={index === draft.length - 1}
              onEnable={() => setDraft(toggle(draft, slider.id))}
              onChanged={reload}
              onMove={(step, part) => move(slider, part, step)}
              onDropOn={(draggedId, position) =>
                setDraft(moveNextTo(draft, draggedId, slider.id, position))
              }
            />
          ))
        : serverList
            .filter((slider) => slider.enabled)
            .map((slider) => (
              <div key={slider.id}>
                <SliderFor slider={slider} />
              </div>
            ))}
      {isEditing && <div className="h-48 sm:h-24" />}
    </>
  );
};

export default Discover;
