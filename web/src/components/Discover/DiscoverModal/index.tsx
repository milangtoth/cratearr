import Modal from '@app/components/Common/Modal';
import { Transition } from '@headlessui/react';
import { useEffect, type ComponentProps } from 'react';

/**
 * A modal that shows as soon as it is rendered. Escape closes it, the focus
 * starts on the safe button and returns to where it was.
 */
const DiscoverModal = (props: ComponentProps<typeof Modal>) => {
  const { onCancel } = props;

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    // The dialog is portaled and fades in, so wait for it
    const timer = setTimeout(() => {
      document
        .querySelector<HTMLElement>(
          '[role="dialog"] [data-testid="modal-cancel-button"]'
        )
        ?.focus();
    }, 50);
    return () => {
      clearTimeout(timer);
      before?.focus?.();
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onCancel?.();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onCancel]);

  return (
    <Transition
      as="div"
      appear
      show
      enter="transition-opacity duration-300"
      enterFrom="opacity-0"
      enterTo="opacity-100"
      leave="transition-opacity duration-300"
      leaveFrom="opacity-100"
      leaveTo="opacity-0"
    >
      <Modal {...props} />
    </Transition>
  );
};

export default DiscoverModal;
