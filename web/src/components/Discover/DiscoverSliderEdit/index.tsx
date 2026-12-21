// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/DiscoverSliderEdit/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import SlideCheckbox from '@app/components/Common/SlideCheckbox';
import CreateSlider from '@app/components/Discover/CreateSlider';
import DiscoverModal from '@app/components/Discover/DiscoverModal';
import SliderFor from '@app/components/Discover/SliderFor';
import {
  sliderTitle,
  sliderTypeName,
} from '@app/components/Discover/constants';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { DiscoverSlider } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import {
  ArrowUturnLeftIcon,
  Bars3Icon,
  ChevronDownIcon,
  ChevronUpIcon,
  PencilIcon,
  XMarkIcon,
} from '@heroicons/react/24/solid';
import axios from 'axios';
import { useRef, useState } from 'react';
import { useDrag, useDrop } from 'react-aria';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.Discover.DiscoverSliderEdit', {
  deletesuccess: 'Deleted the slider.',
  deletefail: 'Failed to delete the slider.',
  remove: 'Remove',
  removeTitle: 'Remove {title}?',
  removeText:
    'This deletes the slider at once, for everyone. It cannot be undone.',
  enable: 'Show {title}',
  moveUp: 'Move {title} up',
  moveDown: 'Move {title} down',
  drag: 'Move {title}. Drag, or use the up and down arrow keys.',
});

type Position = 'above' | 'below';

interface DiscoverSliderEditProps {
  slider: DiscoverSlider;
  isFirst: boolean;
  isLast: boolean;
  onEnable: () => void;
  /** After the server changed this slider or deleted it */
  onChanged: () => void;
  onMove: (step: -1 | 1, part: 'handle' | 'up' | 'down') => void;
  onDropOn: (draggedId: number, position: Position) => void;
}

const DiscoverSliderEdit = ({
  slider,
  isFirst,
  isLast,
  onEnable,
  onChanged,
  onMove,
  onDropOn,
}: DiscoverSliderEditProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const [isEditing, setIsEditing] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const hoverRef = useRef<Position | null>(null);
  const [hover, setHover] = useState<Position | null>(null);
  const title = sliderTitle(intl, slider);

  const { dragProps, isDragging } = useDrag({
    getItems: () => [{ id: String(slider.id) }],
  });

  const { dropProps } = useDrop({
    ref,
    onDropMove: (e) => {
      if (ref.current) {
        const next = e.y < ref.current.offsetHeight / 2 ? 'above' : 'below';
        hoverRef.current = next;
        setHover(next);
      }
    },
    onDropExit: () => {
      hoverRef.current = null;
      setHover(null);
    },
    onDrop: async (e) => {
      const position = hoverRef.current ?? 'below';
      hoverRef.current = null;
      setHover(null);
      for (const item of e.items) {
        if (item.kind === 'text' && item.types.has('id')) {
          onDropOn(Number(await item.getText('id')), position);
          break;
        }
      }
    },
  });

  const deleteSlider = async () => {
    setConfirmDelete(false);
    try {
      await axios.delete(`/api/v1/settings/discover/${slider.id}`);
      addToast(intl.formatMessage(messages.deletesuccess), {
        appearance: 'success',
        autoDismiss: true,
      });
      onChanged();
    } catch {
      addToast(intl.formatMessage(messages.deletefail), {
        appearance: 'error',
        autoDismiss: true,
      });
    }
  };

  const arrow = (step: -1 | 1) => (
    <button
      type="button"
      data-part={step < 0 ? 'up' : 'down'}
      className="rounded p-1 text-gray-400 hover:text-white disabled:text-gray-700"
      onClick={() => onMove(step, step < 0 ? 'up' : 'down')}
      disabled={step < 0 ? isFirst : isLast}
      aria-label={intl.formatMessage(
        step < 0 ? messages.moveUp : messages.moveDown,
        { title }
      )}
    >
      {step < 0 ? (
        <ChevronUpIcon className="h-6 w-6" />
      ) : (
        <ChevronDownIcon className="h-6 w-6" />
      )}
    </button>
  );

  return (
    <div
      data-slider-id={slider.id}
      data-testid="discover-slider-edit-mode"
      className={`relative mb-4 rounded-lg bg-gray-800 shadow-md ${
        isDragging ? 'opacity-30' : 'opacity-100'
      }`}
      {...dropProps}
      ref={ref}
    >
      {hover === 'above' && (
        <div className="absolute -top-3 left-0 w-full border-t-4 border-indigo-500" />
      )}
      {hover === 'below' && (
        <div className="absolute -bottom-2 left-0 w-full border-t-4 border-indigo-500" />
      )}
      <div
        className="flex w-full flex-wrap items-center gap-2 rounded-t-lg bg-gray-900 p-3 text-gray-400 sm:flex-nowrap"
        {...dragProps}
      >
        <button
          type="button"
          data-part="handle"
          className="cursor-grab rounded p-1 hover:text-white"
          aria-label={intl.formatMessage(messages.drag, { title })}
          aria-keyshortcuts="ArrowUp ArrowDown"
          onKeyDown={(e) => {
            if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
              e.preventDefault();
              onMove(e.key === 'ArrowUp' ? -1 : 1, 'handle');
            }
          }}
        >
          <Bars3Icon className="h-6 w-6" />
        </button>
        <div className="min-w-0 flex-1">
          <div className="truncate font-semibold text-gray-200">{title}</div>
          <div className="truncate text-sm">
            {slider.isBuiltIn
              ? '\u00a0'
              : [sliderTypeName(intl, slider.type), slider.data]
                  .filter(Boolean)
                  .join(' · ')}
          </div>
        </div>
        <div className="flex items-center gap-1">
          {!slider.isBuiltIn && (
            <>
              <Button
                buttonType={isEditing ? 'default' : 'warning'}
                buttonSize="sm"
                onClick={() => setIsEditing(!isEditing)}
                aria-expanded={isEditing}
              >
                {isEditing ? <ArrowUturnLeftIcon /> : <PencilIcon />}
                <span>
                  {intl.formatMessage(
                    isEditing ? globalMessages.cancel : globalMessages.edit
                  )}
                </span>
              </Button>
              <Button
                data-testid="discover-slider-remove-button"
                buttonType="danger"
                buttonSize="sm"
                onClick={() => setConfirmDelete(true)}
              >
                <XMarkIcon />
                <span>{intl.formatMessage(messages.remove)}</span>
              </Button>
            </>
          )}
          {arrow(-1)}
          {arrow(1)}
          <SlideCheckbox
            onClick={onEnable}
            checked={slider.enabled}
            aria-label={intl.formatMessage(messages.enable, { title })}
          />
        </div>
      </div>
      {isEditing ? (
        <div className="p-4">
          <CreateSlider
            slider={slider}
            onDone={() => {
              setIsEditing(false);
              onChanged();
            }}
          />
        </div>
      ) : (
        <div className={`-mt-6 p-4 ${slider.enabled ? '' : 'opacity-50'}`}>
          <SliderFor slider={slider} editing />
        </div>
      )}
      {confirmDelete && (
        <DiscoverModal
          title={intl.formatMessage(messages.removeTitle, { title })}
          onCancel={() => setConfirmDelete(false)}
          onOk={deleteSlider}
          okText={intl.formatMessage(messages.remove)}
          okButtonType="danger"
        >
          {intl.formatMessage(messages.removeText)}
        </DiscoverModal>
      )}
    </div>
  );
};

export default DiscoverSliderEdit;
