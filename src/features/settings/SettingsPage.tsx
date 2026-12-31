import { useState } from 'react'
import { FolderOpen, Monitor, PencilLine } from 'lucide-react'
import type { Session } from '../../session/useSession'
import { Switch } from '../../shared/Switch'
import { AutostartSetting } from './AutostartSetting'
import { MobileInbox } from './MobileInbox'
import { deviceNameError, trimDeviceName } from './deviceName'

type SettingsProps = Pick<Session, 'state' | 'commands' | 'services' | 'fileDialog'>

function DeviceNameSetting({ state, commands }: Pick<SettingsProps, 'state' | 'commands'>) {
  const [draft, setDraft] = useState(state.name)
  const { canConfigure } = state.actions
  const name = trimDeviceName(draft)
  const edited = name !== state.name
  const validation = canConfigure ? deviceNameError(draft) : ''
  const canSave = canConfigure && edited && !validation

  return (
    <div className="pref">
      <h2><PencilLine />设备名称</h2>
      <p id="name-hint" role="status">
        {edited && '修改尚未保存。'}
        {state.running ? '当前共享名称为' : '开启共享后，附近设备将看到'}「<bdi>{state.name}</bdi>」。
      </p>
      <form onSubmit={event => {
        event.preventDefault()
        if (canSave) commands.saveName(name)
      }}>
        <input aria-label="设备名称" aria-invalid={!!validation}
          aria-describedby={validation ? 'name-hint name-error' : 'name-hint'}
          required value={canConfigure ? draft : state.name} disabled={!canConfigure} placeholder="输入设备名称"
          onChange={event => setDraft(event.target.value)} />
        <button className="btn primary" type="submit" disabled={!canSave}>保存</button>
      </form>
      {validation && <p id="name-error" role="alert">{validation}</p>}
    </div>
  )
}

export function SettingsPage({ state, commands, services, fileDialog }: SettingsProps) {
  const { locked } = state.actions
  const networkLocked = !state.actions.canConfigure
  return (
    <section className="panel preferences">
      {state.running && <p className="pref-info">先关闭共享，才能修改设备名称{state.capabilities.folders && '和接收文件夹'}。</p>}
      <DeviceNameSetting key={state.name} state={state} commands={commands} />
      {services.listInbox && <MobileInbox
        list={services.listInbox}
        exportFile={commands.exportFile}
        fileDialog={fileDialog}
        lastReceipt={state.history.find(item => item.direction === 'recv')?.id}
      />}
      {state.capabilities.folders && <div className="pref">
        <h2><FolderOpen />接收文件夹</h2>
        <p>{state.saveDir || '尚未设置'}</p>
        <div className="actions">
          <button className="btn subtle" disabled={networkLocked} onClick={commands.chooseFolder}>更改位置</button>
          <button className="btn subtle" disabled={!state.available || !state.saveDir} onClick={commands.openFolder}>打开文件夹</button>
        </div>
      </div>}
      {state.traySupported && <div className="pref tray-row">
        <div>
          <h2><Monitor />启用系统托盘</h2>
          <p>{state.tray ? '关闭窗口后保留托盘图标，可从菜单启停共享或退出应用。'
            : '关闭窗口会退出应用并停止共享。'}</p>
        </div>
        <Switch label="启用系统托盘" on={state.tray} disabled={locked} toggle={() => commands.setTray(!state.tray)} />
      </div>}
      {services.autostart && <AutostartSetting tray={state.tray} access={services.autostart} />}
    </section>
  )
}
