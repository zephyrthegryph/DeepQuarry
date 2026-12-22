import { useRef, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import {
  Box,
  Button,
  Input,
  NoticeBox,
  Section,
  Stack,
} from 'tgui-core/components';
import { SnapshotRetry } from './common/LoadingScreen';
import type { LateChoicesActions } from './generated/LateChoices';

enum Evac {
  Gone = 'Gone',
  Emergency = 'Emergency',
  CrewTransfer = 'Crew Transfer',
  None = 'None',
}

enum Department {
  Command = 'Command',
  Security = 'Security',
  Engineering = 'Engineering',
  Medical = 'Medical',
  Research = 'Research',
  Supply = 'Supply',
  Service = 'Service',
  Expedition = 'Expedition',
  Silicon = 'Silicon',
  Offmap = 'Offmap',
  Unknown = 'Unknown',
}

type Job = {
  title: string;
  priority: number;
  departments: Department[];
  current_positions: number;
  active: number;
  offmap: boolean;
};

type Data = {
  name: string | null;
  duration: string;
  evac: Evac;
  jobs: Job[];
};

const splitJobs = (
  jobs: Job[],
): { favorites: Job[]; departments: { [key: string]: Job[] } } => {
  const favorites: Job[] = [];
  const departments: { [key: string]: Job[] } = {};

  for (const job of jobs) {
    if (job.priority !== 0) {
      favorites.push(job);
    } else {
      for (const department of job.departments) {
        if (department in departments) {
          departments[department].push(job);
        } else {
          departments[department] = [job];
        }
      }
    }
  }

  favorites.sort((a, b) => a.priority - b.priority);

  return {
    favorites,
    departments,
  };
};

export const LateChoices = () => {
  const { config, data, act } = useBackend<Data, LateChoicesActions>();
  // The same job can be listed under multiple departments. Guard the whole
  // picker while a double-click is possible, without assuming a reservation.
  const lastSubmission = useRef(-Infinity);
  function requestJoin(title: string) {
    const now = performance.now();
    if (now - lastSubmission.current < 750) return;
    lastSubmission.current = now;
    act('join', { job: title });
  }
  const opening = !!config.opening && !Array.isArray(data.jobs);

  const { name, duration, evac, jobs = [] } = data;

  const [search, setSearch] = useState('');
  const query = search.trim().toLowerCase();
  const visible = query
    ? jobs.filter(
        (job) =>
          job.title.toLowerCase().includes(query) ||
          job.departments.some((department) =>
            department.toLowerCase().includes(query),
          ),
      )
    : jobs;
  const { favorites, departments } = splitJobs(visible);

  return (
    // The job list fills the available space. Measuring its empty loading
    // state would shrink the native frame to the heading and search box.
    <Window hideStatus width={300} height={660} autoFit={false}>
      <Window.Content>
        <Stack fill vertical>
          <Stack.Item>
            <Section title="Late Join">
              <Box fontSize={1.4} textAlign="center">
                {opening ? 'Checking available jobs…' : `Welcome, ${name}`}
                {opening && (
                  <SnapshotRetry generation={config.window?.generation} />
                )}
              </Box>
              <Box fontSize={1.2} textAlign="center">
                {opening
                  ? 'You can search while waiting.'
                  : `Round Duration: ${duration}`}
              </Box>
            </Section>
          </Stack.Item>
          <Stack.Item>
            <Evacuation evac={evac} />
            <Input
              fluid
              placeholder="Search jobs or departments"
              value={search}
              onChange={setSearch}
            />
          </Stack.Item>
          <Stack.Item grow style={{ minHeight: 0 }}>
            <div className="LateChoices__positions">
              <h2>Choose a position</h2>
              <div className="LateChoices__jobs">
                {!opening && !visible.length && (
                  <Box color="label">
                    {query ? 'No matching positions.' : 'No positions available.'}
                  </Box>
                )}
                {favorites.length ? (
                  <Section title={<DepartmentTitle department="Favorites" />}>
                    {favorites.map((job) => (
                      <JobButton
                        key={job.title}
                        job={job}
                        requestJoin={requestJoin}
                      />
                    ))}
                  </Section>
                ) : null}
                {Object.entries(departments)
                  .sort((a, b) => a[0].localeCompare(b[0]))
                  .map(([dept, jobs]) => (
                    <Section
                      title={<DepartmentTitle department={dept} />}
                      key={dept}
                    >
                      {jobs.map((job) => (
                        <JobButton
                          key={job.title}
                          job={job}
                          requestJoin={requestJoin}
                        />
                      ))}
                    </Section>
                  ))}
              </div>
            </div>
          </Stack.Item>
        </Stack>
      </Window.Content>
    </Window>
  );
};

const Evacuation = (props: { evac: Evac }) => {
  const { evac } = props;

  switch (evac) {
    case Evac.None:
      return null;
    case Evac.CrewTransfer:
      return (
        <NoticeBox>
          The vessel is currently undergoing crew transfer procedures.
        </NoticeBox>
      );
    case Evac.Emergency:
      return (
        <NoticeBox danger>
          The vessel is currently undergoing evacuation procedures.
        </NoticeBox>
      );
    case Evac.Gone:
      return <NoticeBox danger>The vessel has been evacuated.</NoticeBox>;
    default:
      return null;
  }
};

const priorityToColor = (priority: number): string => {
  switch (priority) {
    case 1:
      return 'good';
    case 2:
      return 'average';
    case 3:
      return 'bad';
    default:
      return '';
  }
};

const JobButton = (props: {
  job: Job;
  requestJoin: (title: string) => void;
}) => {
  const { job } = props;
  return (
    <Button
      fluid
      color={priorityToColor(job.priority)}
      onClick={() => props.requestJoin(job.title)}
    >
      <Stack>
        <Stack.Item grow>{job.title}</Stack.Item>
        <Stack.Item>
          ({job.current_positions}) (Active: {job.active})
        </Stack.Item>
      </Stack>
    </Button>
  );
};

const DepartmentTitle = (props: { department: string }) => {
  const { department } = props;

  switch (department) {
    case 'Favorites':
      return (
        <Box backgroundColor="#4d9121" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Command:
      return (
        <Box backgroundColor="#2f2f7f" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Security:
      return (
        <Box backgroundColor="#8e2929" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Engineering:
      return (
        <Box backgroundColor="#7f6e2c" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Medical:
      return (
        <Box backgroundColor="#026865" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Research:
      return (
        <Box backgroundColor="#ad6bad" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Supply:
      return (
        <Box backgroundColor="#9b633e" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Service:
      return (
        <Box backgroundColor="#515151" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Expedition:
      return (
        <Box backgroundColor="#515151" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Silicon:
      return (
        <Box backgroundColor="#3f823f" p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Offmap:
      return (
        <Box p={1} m={-1}>
          {department}
        </Box>
      );
    case Department.Unknown:
      return (
        <Box p={1} m={-1}>
          {department}
        </Box>
      );
    default:
      return department;
  }
};
