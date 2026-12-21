import { ArrowRightCircleIcon } from '@heroicons/react/24/outline';
import Link from 'next/link';

const SliderHeader = ({
  title,
  linkUrl,
}: {
  title: string;
  linkUrl?: string;
}) => (
  <div className="slider-header">
    {linkUrl ? (
      <Link href={linkUrl} className="slider-title min-w-0 pr-16">
        <span className="truncate">{title}</span>
        <ArrowRightCircleIcon />
      </Link>
    ) : (
      <h3 className="slider-title">
        <span>{title}</span>
      </h3>
    )}
  </div>
);

export default SliderHeader;
