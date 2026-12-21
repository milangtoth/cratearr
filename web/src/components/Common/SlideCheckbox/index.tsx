// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Common/SlideCheckbox/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

type SlideCheckboxProps = {
  onClick: () => void;
  checked?: boolean;
  'aria-label'?: string;
};

const SlideCheckbox = ({
  onClick,
  checked = false,
  'aria-label': ariaLabel,
}: SlideCheckboxProps) => {
  return (
    <span
      role="switch"
      tabIndex={0}
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={() => {
        onClick();
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onClick();
        }
      }}
      className={`relative inline-flex h-5 w-10 flex-shrink-0 cursor-pointer items-center justify-center pt-2 focus:outline-none`}
    >
      <span
        aria-hidden="true"
        className={`${
          checked ? 'bg-indigo-500' : 'bg-gray-700'
        } absolute mx-auto h-4 w-9 rounded-full transition-colors duration-200 ease-in-out`}
      />
      <span
        aria-hidden="true"
        className={`${
          checked ? 'translate-x-5' : 'translate-x-0'
        } absolute left-0 inline-block h-5 w-5 rounded-full border border-gray-200 bg-white shadow transition-transform duration-200 ease-in-out group-focus:border-blue-300 group-focus:ring`}
      />
    </span>
  );
};

export default SlideCheckbox;
