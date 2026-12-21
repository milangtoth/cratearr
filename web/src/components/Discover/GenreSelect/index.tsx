import type { DiscoverGenre } from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import { useId } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.Discover.GenreSelect', {
  genre: 'Genre',
  allgenres: 'All genres',
});

interface GenreSelectProps {
  value: string;
  onChange: (genre: string) => void;
}

/** Narrows a list to one genre. */
const GenreSelect = ({ value, onChange }: GenreSelectProps) => {
  const intl = useIntl();
  const id = useId();
  const { data: genres } = useSWR<DiscoverGenre[]>('/api/v1/discover/genres');

  return (
    <div className="w-full sm:w-64">
      <label htmlFor={id}>{intl.formatMessage(messages.genre)}</label>
      <select
        id={id}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full"
      >
        <option value="">{intl.formatMessage(messages.allgenres)}</option>
        {(genres ?? []).map((genre) => (
          <option key={genre.id} value={String(genre.id)}>
            {genre.name}
          </option>
        ))}
      </select>
    </div>
  );
};

export default GenreSelect;
