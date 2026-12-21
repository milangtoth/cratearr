import Link from 'next/link';

interface DiscoverTabsProps {
  tabs: { href: string; label: string; active: boolean }[];
}

/** Links that look like tabs: each is a page of its own, so back and reload work. */
const DiscoverTabs = ({ tabs }: DiscoverTabsProps) => (
  <nav className="mb-4 border-b border-gray-700">
    <ul className="-mb-px flex space-x-6">
      {tabs.map((tab) => (
        <li key={tab.href}>
          <Link
            href={tab.href}
            replace
            scroll={false}
            aria-current={tab.active ? 'page' : undefined}
            className={`block whitespace-nowrap border-b-2 px-1 py-3 text-base font-medium ${
              tab.active
                ? 'border-indigo-500 text-indigo-400'
                : 'border-transparent text-gray-400 hover:border-gray-500 hover:text-gray-200'
            }`}
          >
            {tab.label}
          </Link>
        </li>
      ))}
    </ul>
  </nav>
);

export default DiscoverTabs;
