import { UIAbility } from '@kit.AbilityKit'
import { window } from '@kit.ArkUI'
import { session } from '../platform/Session'

export default class EntryAbility extends UIAbility {
  onCreate(): void {
    session.initialize(this.context)
  }

  onWindowStageCreate(stage: window.WindowStage): void {
    stage.loadContent('pages/Index')
  }

  onForeground(): void {
    session.visibility(true)
  }

  onBackground(): void {
    session.visibility(false)
  }

  onDestroy(): void {
    session.close()
  }
}
