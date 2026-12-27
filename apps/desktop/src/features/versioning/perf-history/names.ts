/** O nome de um perfil citado num teste antigo. */
import i18n from '../../../i18n';
import type { TestProfile } from '../../../lib/ipc/bindings';
import { DEFAULT_PROFILE, profileName } from '../../test/profiles/text';

/**
 * O nome atual do perfil; "Padrão" para o fixo; senão o gravado no teste (vazio quando o teste
 * é de um perfil apagado e não guardou o nome).
 */
export function storedProfileName(
  profiles: readonly TestProfile[],
  id: string,
  stored: string,
): string {
  const known = profiles.find((profile) => profile.id === id);
  if (known) return profileName(known);
  return id === DEFAULT_PROFILE ? i18n.t('padrao', { ns: 'perfis' }) : stored;
}
