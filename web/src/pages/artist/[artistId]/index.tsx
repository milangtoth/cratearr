import ArtistDetails from '@app/components/ArtistDetails';
import { useRouter } from 'next/router';

// A new key per artist, so state such as an open text doesn't carry over
const ArtistPage = () => <ArtistDetails key={useRouter().asPath} />;

export default ArtistPage;
