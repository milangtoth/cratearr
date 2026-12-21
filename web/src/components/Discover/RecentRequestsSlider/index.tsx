// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/RecentRequestsSlider/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { sliderTitles } from '@app/components/Discover/constants';
import RequestCard from '@app/components/RequestCard';
import Slider from '@app/components/Slider';
import type { RequestPage } from '@app/types/request';
import { refreshWhileBusy } from '@app/utils/downloads';
import { ArrowRightCircleIcon } from '@heroicons/react/24/outline';
import Link from 'next/link';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const RecentRequestsSlider = () => {
  const intl = useIntl();
  const {
    data: requests,
    error: requestError,
    mutate,
  } = useSWR<RequestPage>(
    '/api/v1/request?filter=all&take=10&sort=added&skip=0',
    {
      revalidateOnMount: true,
      refreshInterval: refreshWhileBusy,
    }
  );

  if (requests && requests.results.length === 0 && !requestError) {
    return null;
  }

  return (
    <>
      <div className="slider-header">
        <Link href="/requests?filter=all" className="slider-title">
          <span>{intl.formatMessage(sliderTitles.recentrequests)}</span>
          <ArrowRightCircleIcon />
        </Link>
      </div>

      <Slider
        sliderKey="requests"
        isLoading={!requests}
        items={(requests?.results ?? []).map((request) => (
          <RequestCard
            key={`request-slider-item-${request.id}`}
            request={request}
            onChange={() => mutate()}
          />
        ))}
        placeholder={<RequestCard.Placeholder />}
      />
    </>
  );
};

export default RecentRequestsSlider;
