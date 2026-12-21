import Header from '@app/components/Common/Header';
import PageTitle from '@app/components/Common/PageTitle';

interface PlaceholderProps {
  title: string;
  /** Roadmap milestone that implements the page (docs/06-roadmap.md) */
  milestone: string;
  children: React.ReactNode;
}

/** Stands in for pages that later milestones build. Not translated on purpose. */
const Placeholder = ({ title, milestone, children }: PlaceholderProps) => (
  <>
    <PageTitle title={title} />
    <div className="mb-4 mt-8">
      <Header>{title}</Header>
    </div>
    <div className="rounded-lg bg-gray-800 p-6 text-gray-300 ring-1 ring-gray-700">
      <p>{children}</p>
      <p className="mt-2 text-sm text-gray-400">
        Not built yet. Planned for milestone {milestone}.
      </p>
    </div>
  </>
);

export default Placeholder;
