import { useI18n } from '../i18n';
import { useApp } from '../store/AppStore';
import { SlidersIcon } from './Icons';

/** The low-end mode switch, the same in the profile and in the reader's settings. */
export function LowEndSwitch() {
  const { t } = useI18n();
  const app = useApp();
  return (
    <button className="menu-row" role="switch" aria-checked={app.lowEnd} data-setting-low-end onClick={() => app.setLowEnd(v => !v)}>
      <SlidersIcon style={{ color: 'var(--color-accent-2-700)' }} />
      <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 2, textAlign: 'left' }}>
        <span style={{ fontSize: 14, fontWeight: 600 }}>{t('lowEnd.title')}</span>
        <span className="muted" style={{ fontSize: 12 }}>{t('lowEnd.hint')}</span>
      </span>
      <span className={`switch${app.lowEnd ? ' switch--on' : ''}`} aria-hidden="true"><span className="switch__knob" /></span>
    </button>
  );
}
