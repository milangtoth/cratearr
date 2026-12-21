// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/RecentRequestsSlider/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { sliderNotes, sliderTitles } from '@app/components/Discover/constants';
import SliderHeader from '@app/components/Discover/SliderHeader';
import RequestCard from '@app/components/RequestCard';
import Slider from '@app/components/Slider';
import type { RequestPage } from '@app/types/request';
import { refreshWhileBusy } from '@app/utils/downloads';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const RecentRequestsSlider = ({ editing = false }: { editing?: boolean }) => {
  const intl = useIntl();
  const {
    data: requests,
    error,
    mutate,
  } = useSWR<RequestPage>(
    '/api/v1/request?filter=all&take=10&sort=added&skip=0',
    {
      revalidateOnMount: true,
      refreshInterval: refreshWhileBusy,
    }
  );
  const isEmpty = (!!requests && requests.results.length === 0) || !!error;

  if (!editing && isEmpty) {
    return null;
  }

  const title = intl.formatMessage(sliderTitles.recentRequests);

  return (
    <section aria-label={title}>
      <SliderHeader title={title} linkUrl="/requests?filter=all" />
      <Slider
        sliderKey="requests"
        isLoading={!requests && !error}
        isEmpty={isEmpty}
        emptyMessage={
          <span className="block whitespace-normal px-4 text-base">
            {intl.formatMessage(sliderNotes.emptyEditing)}
          </span>
        }
        items={(requests?.results ?? []).map((request) => (
          <RequestCard
            key={`request-slider-item-${request.id}`}
            request={request}
            onChange={() => mutate()}
          />
        ))}
        placeholder={<RequestCard.Placeholder />}
      />
    </section>
  );
};

export default RecentRequestsSlider;
