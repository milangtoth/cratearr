import AlbumDetails from '@app/components/AlbumDetails';
import { useRouter } from 'next/router';

// A new key per album, so state such as an open text doesn't carry over
const AlbumPage = () => <AlbumDetails key={useRouter().asPath} />;

export default AlbumPage;
