// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Common/PageTitle/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import useSettings from '@app/hooks/useSettings';
import Head from 'next/head';

interface PageTitleProps {
  title: string | (string | undefined)[];
}

const PageTitle = ({ title }: PageTitleProps) => {
  const settings = useSettings();

  const titleText = `${
    Array.isArray(title) ? title.filter(Boolean).join(' - ') : title
  } - ${settings.currentSettings.applicationTitle}`;

  return (
    <Head>
      <title>{titleText}</title>
    </Head>
  );
};

export default PageTitle;
