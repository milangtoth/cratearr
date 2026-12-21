// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/types/custom.d.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

/* eslint-disable */
declare module '*.svg' {
  const content: import('react').FC<import('react').SVGProps<SVGSVGElement>>;
  export default content;
}

declare module '*.jpg' {
  const content: any;
  export default content;
}
declare module '*.jpeg' {
  const content: any;
  export default content;
}

declare module '*.gif' {
  const content: any;
  export default content;
}

declare module '*.png' {
  const content: any;
  export default content;
}

declare module '*.css';
declare module '@fontsource-variable/inter';
