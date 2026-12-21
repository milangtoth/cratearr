// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Settings/SettingsServices.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Alert from '@app/components/Common/Alert';
import Badge from '@app/components/Common/Badge';
import Button from '@app/components/Common/Button';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import Modal from '@app/components/Common/Modal';
import PageTitle from '@app/components/Common/PageTitle';
import CopyButton from '@app/components/Settings/CopyButton';
import LidarrModal from '@app/components/Settings/LidarrModal';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import type { WebhookInfo } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { Transition } from '@headlessui/react';
import {
  MusicalNoteIcon,
  PencilIcon,
  PlusIcon,
  TrashIcon,
} from '@heroicons/react/24/solid';
import type { LidarrSettings } from '@server/lib/settings';
import axios from 'axios';
import { Fragment, useState } from 'react';
import { FormattedRelativeTime, useIntl } from 'react-intl';
import useSWR, { mutate } from 'swr';

const messages = defineMessages('components.Settings', {
  services: 'Services',
  lidarrsettings: 'Lidarr Settings',
  lidarrSettingsDescription:
    'Connect the Lidarr server that approved requests go to. If you run a second one, mark it as secondary.',
  deleteserverconfirm: 'Are you sure you want to delete this server?',
  deletefailed: 'Something went wrong while deleting the server.',
  ssl: 'SSL',
  default: 'Default',
  secondary: 'Secondary',
  environment: 'Set by environment',
  address: 'Address',
  activeProfile: 'Active Profile',
  addlidarr: 'Add Lidarr Server',
  noDefaultLidarr:
    'Mark a Lidarr server that is not secondary as the default. Without one, requests cannot be processed.',
  deleteServer: 'Delete {serverType} Server',
  webhook: 'Lidarr Webhook',
  webhookDescription:
    'Lidarr tells Cratearr when music is grabbed, imported or deleted, so statuses change at once. Without it, Cratearr still checks every few minutes.',
  webhookAddress: 'Webhook address',
  webhookCopied: 'Webhook address copied.',
  webhookSteps:
    'In Lidarr, go to Settings > Connect, add a Webhook and paste the address. Set the method to POST and turn on: On Grab, On Release Import, On Upgrade, On Rename, On Album Delete and On Artist Delete.',
  webhookReach:
    'Lidarr must be able to reach this address. Inside one Docker network that is e.g. <code>http://cratearr:5055</code> instead of the address you use in the browser.',
  webhookSecret:
    'The address holds a secret token. Anyone who has it can send events to Cratearr, so keep it private.',
  webhookReceived: 'Last received',
  webhookNever: 'Never',
  webhookError: "The webhook address can't be loaded right now.",
});

/** Used by the override rules, which come back in M8. */
export interface DVRTestResponse {
  profiles: {
    id: number;
    name: string;
  }[];
  rootFolders: {
    id: number;
    path: string;
  }[];
  tags: {
    id: number;
    label: string;
  }[];
  urlBase?: string;
}

interface ServerInstanceProps {
  server: LidarrSettings;
  onEdit: () => void;
  onDelete: () => void;
}

const ServerInstance = ({ server, onEdit, onDelete }: ServerInstanceProps) => {
  const intl = useIntl();

  const internalUrl = `${server.useSsl ? 'https' : 'http'}://${server.hostname}:${server.port}${server.baseUrl}`;
  const serviceUrl = server.externalUrl || internalUrl;

  return (
    <li className="col-span-1 rounded-lg bg-gray-800 shadow ring-1 ring-gray-500">
      <div className="flex w-full items-center justify-between space-x-6 p-6">
        <div className="flex-1 truncate">
          <div className="mb-2 flex items-center space-x-2">
            <h3 className="truncate font-medium leading-5 text-white">
              <a
                href={serviceUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="transition duration-300 hover:text-white hover:underline"
              >
                {server.name}
              </a>
            </h3>
            {server.isDefault && (
              <Badge>{intl.formatMessage(messages.default)}</Badge>
            )}
            {server.isSecondary && (
              <Badge badgeType="warning">
                {intl.formatMessage(messages.secondary)}
              </Badge>
            )}
            {server.locked && (
              <Badge badgeType="warning">
                {intl.formatMessage(messages.environment)}
              </Badge>
            )}
            {server.useSsl && (
              <Badge badgeType="success">
                {intl.formatMessage(messages.ssl)}
              </Badge>
            )}
          </div>
          <p className="mt-1 truncate text-sm leading-5 text-gray-300">
            <span className="mr-2 font-bold">
              {intl.formatMessage(messages.address)}
            </span>
            <a
              href={internalUrl}
              target="_blank"
              rel="noopener noreferrer"
              className="transition duration-300 hover:text-white hover:underline"
            >
              {internalUrl}
            </a>
          </p>
          <p className="mt-1 truncate text-sm leading-5 text-gray-300">
            <span className="mr-2 font-bold">
              {intl.formatMessage(messages.activeProfile)}
            </span>
            {server.activeProfileName || '–'}
          </p>
        </div>
        <a
          href={serviceUrl}
          target="_blank"
          rel="noopener noreferrer"
          className="opacity-50 hover:opacity-100"
        >
          <MusicalNoteIcon className="h-10 w-10 flex-shrink-0" />
        </a>
      </div>
      <div className="border-t border-gray-500">
        <div className="-mt-px flex">
          <div className="flex w-0 flex-1 border-r border-gray-500">
            <button
              onClick={() => onEdit()}
              className="focus:ring-blue relative -mr-px inline-flex w-0 flex-1 items-center justify-center rounded-bl-lg border border-transparent py-4 text-sm font-medium leading-5 text-gray-200 transition duration-150 ease-in-out hover:text-white focus:z-10 focus:border-gray-500 focus:outline-none"
            >
              <PencilIcon className="mr-2 h-5 w-5" />
              <span>{intl.formatMessage(globalMessages.edit)}</span>
            </button>
          </div>
          {!server.locked && (
            <div className="-ml-px flex w-0 flex-1">
              <button
                onClick={() => onDelete()}
                className="focus:ring-blue relative inline-flex w-0 flex-1 items-center justify-center rounded-br-lg border border-transparent py-4 text-sm font-medium leading-5 text-gray-200 transition duration-150 ease-in-out hover:text-white focus:z-10 focus:border-gray-500 focus:outline-none"
              >
                <TrashIcon className="mr-2 h-5 w-5" />
                <span>{intl.formatMessage(globalMessages.delete)}</span>
              </button>
            </div>
          )}
        </div>
      </div>
    </li>
  );
};

const WebhookSection = () => {
  const intl = useIntl();
  const { data, error } = useSWR<WebhookInfo>(
    '/api/v1/settings/lidarr/webhook',
    { refreshInterval: 30000 }
  );
  const address = data ? `${window.location.origin}${data.path}` : '';

  return (
    <div className="mt-10" data-testid="lidarr-webhook">
      <div className="mb-6">
        <h3 className="heading">{intl.formatMessage(messages.webhook)}</h3>
        <p className="description">
          {intl.formatMessage(messages.webhookDescription)}
        </p>
      </div>
      <div className="section max-w-6xl">
        {!data && !error && <LoadingSpinner />}
        {error && !data && (
          <p className="text-gray-400">
            {intl.formatMessage(messages.webhookError)}
          </p>
        )}
        {data && (
          <>
            <div className="form-row">
              <label htmlFor="webhookAddress" className="text-label">
                {intl.formatMessage(messages.webhookAddress)}
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <input
                    id="webhookAddress"
                    type="text"
                    className="rounded-l-only"
                    value={address}
                    readOnly
                    onFocus={(e) => e.currentTarget.select()}
                  />
                  <CopyButton
                    textToCopy={address}
                    toastMessage={intl.formatMessage(messages.webhookCopied)}
                    key={address}
                  />
                </div>
              </div>
            </div>
            <div className="mt-4 space-y-2 text-sm text-gray-300">
              <p>{intl.formatMessage(messages.webhookSteps)}</p>
              <p>
                {intl.formatMessage(messages.webhookReach, {
                  code: (msg: React.ReactNode) => (
                    <code className="bg-gray-800/50">{msg}</code>
                  ),
                })}
              </p>
              <p className="text-yellow-300">
                {intl.formatMessage(messages.webhookSecret)}
              </p>
              <p>
                <span className="font-bold">
                  {intl.formatMessage(messages.webhookReceived)}:
                </span>{' '}
                {data.lastReceivedAt ? (
                  <FormattedRelativeTime
                    value={Math.floor(
                      (new Date(data.lastReceivedAt).getTime() - Date.now()) /
                        1000
                    )}
                    updateIntervalInSeconds={1}
                    numeric="auto"
                  />
                ) : (
                  intl.formatMessage(messages.webhookNever)
                )}
              </p>
            </div>
          </>
        )}
      </div>
    </div>
  );
};

const SettingsServices = () => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const {
    data,
    error,
    mutate: revalidate,
  } = useSWR<LidarrSettings[]>('/api/v1/settings/lidarr');
  const [editModal, setEditModal] = useState<{
    open: boolean;
    lidarr: LidarrSettings | null;
  }>({ open: false, lidarr: null });
  const [deleteId, setDeleteId] = useState<number | null>(null);

  const deleteServer = async () => {
    try {
      await axios.delete(`/api/v1/settings/lidarr/${deleteId}`);
    } catch {
      addToast(intl.formatMessage(messages.deletefailed), {
        autoDismiss: true,
        appearance: 'error',
      });
    }
    setDeleteId(null);
    revalidate();
    mutate('/api/v1/settings/public');
  };

  return (
    <>
      <PageTitle
        title={[
          intl.formatMessage(messages.services),
          intl.formatMessage(globalMessages.settings),
        ]}
      />
      <div className="mb-6">
        <h3 className="heading">
          {intl.formatMessage(messages.lidarrsettings)}
        </h3>
        <p className="description">
          {intl.formatMessage(messages.lidarrSettingsDescription)}
        </p>
      </div>
      {editModal.open && (
        <LidarrModal
          lidarr={editModal.lidarr}
          onClose={() => setEditModal({ open: false, lidarr: null })}
          onSave={() => {
            revalidate();
            mutate('/api/v1/settings/public');
            setEditModal({ open: false, lidarr: null });
          }}
        />
      )}
      <Transition
        as={Fragment}
        show={deleteId !== null}
        enter="transition-opacity ease-in-out duration-300"
        enterFrom="opacity-0"
        enterTo="opacity-100"
        leave="transition-opacity ease-in-out duration-300"
        leaveFrom="opacity-100"
        leaveTo="opacity-0"
      >
        <Modal
          okText={intl.formatMessage(globalMessages.delete)}
          okButtonType="danger"
          onOk={() => deleteServer()}
          onCancel={() => setDeleteId(null)}
          title={intl.formatMessage(messages.deleteServer, {
            serverType: 'Lidarr',
          })}
        >
          {intl.formatMessage(messages.deleteserverconfirm)}
        </Modal>
      </Transition>
      <div className="section">
        {!data && !error && <LoadingSpinner />}
        {data && !error && (
          <>
            {data.length > 0 &&
              !data.some(
                (server) => server.isDefault && !server.isSecondary
              ) && (
                <Alert title={intl.formatMessage(messages.noDefaultLidarr)} />
              )}
            <ul className="grid max-w-6xl grid-cols-1 gap-6 lg:grid-cols-2 xl:grid-cols-3">
              {data.map((server) => (
                <ServerInstance
                  key={server.id}
                  server={server}
                  onEdit={() => setEditModal({ open: true, lidarr: server })}
                  onDelete={() => setDeleteId(server.id)}
                />
              ))}
              <li className="col-span-1 h-32 rounded-lg border-2 border-dashed border-gray-400 shadow sm:h-44">
                <div className="flex h-full w-full items-center justify-center">
                  <Button
                    buttonType="ghost"
                    className="mb-3 mt-3"
                    onClick={() => setEditModal({ open: true, lidarr: null })}
                  >
                    <PlusIcon />
                    <span>{intl.formatMessage(messages.addlidarr)}</span>
                  </Button>
                </div>
              </li>
            </ul>
          </>
        )}
      </div>
      <WebhookSection />
    </>
  );
};

export default SettingsServices;
