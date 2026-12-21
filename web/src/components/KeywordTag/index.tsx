// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/KeywordTag/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Spinner from '@app/assets/spinner.svg';
import Tag from '@app/components/Common/Tag';
import type { Keyword } from '@server/models/common';
import useSWR from 'swr';

type KeywordTagProps = {
  keywordId: number;
};

const KeywordTag = ({ keywordId }: KeywordTagProps) => {
  const { data, error } = useSWR<Keyword>(`/api/v1/keyword/${keywordId}`);

  if (!data && !error) {
    return (
      <Tag>
        <Spinner className="h-4 w-4" />
      </Tag>
    );
  }

  return <Tag>{data?.name}</Tag>;
};

export default KeywordTag;
