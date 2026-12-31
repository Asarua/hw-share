import type { Session } from '../../session/useSession'
import { Composer } from './Composer'
import { Nearby } from './Nearby'
import type { Sharing } from './useSharing'

type SharePageProps = Pick<Session, 'state' | 'commands'> & {
  sharing: Sharing
  edit: () => void
}

export function SharePage({ state, commands, sharing, edit }: SharePageProps) {
  return (
    <div className={state.sending ? 'workspace sending' : 'workspace'}>
      <Nearby state={state} sharing={sharing} edit={edit} openFolder={commands.openFolder} />
      <Composer state={state} commands={commands} sharing={sharing} />
    </div>
  )
}
