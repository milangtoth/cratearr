import DiscoverList from '@app/components/Discover/DiscoverList';
import { encodeURIExtraParams } from '@app/hooks/useDiscover';
import type { NextPage } from 'next';
import { useRouter } from 'next/router';

const DiscoverTagPage: NextPage = () => {
  const router = useRouter();
  const raw = router.query.tag as string;
  // The router leaves the address's escapes in
  const tag = (() => {
    try {
      return decodeURIComponent(raw);
    } catch {
      return raw;
    }
  })();
  return (
    <DiscoverList
      title={tag}
      endpoint={`/api/v1/discover/tag/${encodeURIExtraParams(tag)}/artists`}
      kind="artists"
    />
  );
};

export default DiscoverTagPage;
