/**
 * Botão "▶ Testar ▾" do cabeçalho do pack (SPEC T05 e T13; `testButton` em
 * `design/system/components.js`). Registrado em `pack-editor/header/slots.ts` (`test`).
 *
 * Estados: "Testar" (pronto); "Testando… ver progresso" com a barrinha de progresso (preparando);
 * "● Jogo aberto: ver teste" (jogo aberto); "Buscando o culpado: ver progresso" (busca do
 * culpado, D-12). Nos três últimos, o clique leva à tela do teste (CA-T13-08; na busca, ao modo
 * da busca). Com o jogo de outro pack aberto, o clique explica que é um jogo por vez e oferece
 * ir para o teste dele.
 *
 * O ▾ abre o menu em grupos (`menu-items.ts`), com os diálogos fora do menu (`testDialogs`).
 */
import * as MenuPrimitive from '@radix-ui/react-dropdown-menu';
import { useNavigate } from '@tanstack/react-router';
import { ChevronDown, Play } from 'lucide-react';
import { Fragment, useState, type CSSProperties } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '../../components/common/ConfirmDialog';
import { Loader } from '../../components/ui/loader';
import { buttonVariants } from '../../components/ui/button';
import { Icon } from '../../components/ui/icon';
import { MenuContent, MenuItem, MenuSeparator } from '../../components/ui/menu';
import { showToast } from '../../components/ui/toast';
import { Tooltip } from '../../components/ui/tooltip';
import { cn } from '../../lib/cn';
import type { PackId } from '../../lib/ipc/bindings';
import { appErrorMessage, toAppError } from '../../lib/ipc/errors';
import { useTestSettings } from '../pack-editor/api';
import type { HeaderSlotProps } from '../pack-editor/header/slots';
import { useRevealInstance, useTestSessions } from './api';
import {
  TEST_MENU_GROUPS,
  isMenuBlock,
  itemsOf,
  testDialogs,
  testMenuItems,
  type TestMenuContext,
} from './menu-items';
import { useTestProfiles } from './profiles/api';
import { DEFAULT_PROFILE, shortProfileName } from './profiles/text';
import { useGame, useTestStore } from './store';

export type TestButtonState = 'ready' | 'preparing' | 'running' | 'bisecting';

/** Abre a tela do teste do pack (de uma sessão gravada, com `sessionId`). */
export function useOpenTest() {
  const navigate = useNavigate();
  return (packId: PackId, sessionId?: string, bisect = false) => {
    void navigate({
      to: '/packs/$packId/teste',
      params: { packId },
      search: bisect ? { modo: 'busca' } : sessionId ? { sessao: sessionId } : {},
    });
  };
}

export function TestButton({ packId, pack }: HeaderSlotProps) {
  const { t } = useTranslation('teste');
  const { t: tBisect } = useTranslation('buscaDoCulpado');
  const game = useGame();
  // Só o que o botão mostra: o teste inteiro muda a cada lote do console.
  const runStatus = useTestStore((store) => store.runs[packId]?.status);
  const progress = useTestStore((store) => store.runs[packId]?.progress);
  const start = useTestStore((store) => store.start);
  const openTest = useOpenTest();
  const [menuOpen, setMenuOpen] = useState(false);
  const [dialog, setDialog] = useState<string | null>(null);
  const [otherOpen, setOtherOpen] = useState(false);
  const profiles = useTestProfiles(packId);

  const here = game?.packId === packId ? game : null;
  const other = game && game.packId !== packId ? game : null;
  const state: TestButtonState = here
    ? here.state === 'bisecting'
      ? 'bisecting'
      : here.state === 'running'
        ? 'running'
        : 'preparing'
    : runStatus === 'preparing' || runStatus === 'running'
      ? runStatus
      : 'ready';
  const percent = progress?.total ? Math.min(100, (progress.current / progress.total) * 100) : null;

  const onMain = () => {
    if (state !== 'ready') {
      openTest(packId, undefined, state === 'bisecting');
      return;
    }
    if (other) {
      setOtherOpen(true);
      return;
    }
    void start(packId);
    openTest(packId);
  };

  const label = {
    ready: t('botao.testar'),
    preparing: t('botao.preparando'),
    running: t('botao.aberto'),
    bisecting: tBisect('botao'),
  }[state];
  // Perfil do teste fora do Padrão: "Testar · PC fraco" (L-08).
  const activeProfile =
    state === 'ready' && profiles.data && profiles.data.active !== DEFAULT_PROFILE
      ? profiles.data.profiles.find((profile) => profile.id === profiles.data.active)
      : undefined;

  return (
    <>
      <div
        className={cn(
          'testbtn',
          state === 'bisecting' ? 'testbtn--running testbtn--bisect' : `testbtn--${state}`,
          activeProfile && 'testbtn--profile',
        )}
      >
        <span className="testbtn__antenna" aria-hidden="true">
          <i />
          <i />
          <i />
          <i />
        </span>
        <button
          type="button"
          className={cn(buttonVariants({ variant: 'primary' }), 'testbtn__main')}
          onClick={onMain}
        >
          {state === 'running' ? (
            <span className="live" aria-hidden="true" />
          ) : state === 'preparing' || state === 'bisecting' ? (
            <Loader />
          ) : (
            <Icon icon={Play} className="icon--fill" />
          )}
          <span>{label}</span>
          {activeProfile ? (
            <>
              {/* O espaço separa as palavras também no nome acessível ("Testar PC fraco"). */}{' '}
              <span className="testbtn__profile">
                <span aria-hidden="true">· </span>
                {shortProfileName(activeProfile)}
              </span>
            </>
          ) : null}
          {state === 'preparing' || state === 'bisecting' ? (
            <span className="testbtn__progress" aria-hidden="true">
              <span style={{ '--p': `${String(percent ?? 12)}%` } as CSSProperties} />
            </span>
          ) : null}
        </button>
        <MenuPrimitive.Root modal={false} open={menuOpen} onOpenChange={setMenuOpen}>
          <Tooltip content={t('botao.maisOpcoes')}>
            <MenuPrimitive.Trigger
              className={cn(buttonVariants({ variant: 'primary' }), 'testbtn__more')}
            >
              <Icon icon={ChevronDown} />
              <span className="sr-only">{t('botao.maisOpcoes')}</span>
            </MenuPrimitive.Trigger>
          </Tooltip>
          {menuOpen ? (
            <TestMenu
              packId={packId}
              pack={pack}
              openTest={(sessionId) => {
                openTest(packId, sessionId);
              }}
              openDialog={setDialog}
            />
          ) : null}
        </MenuPrimitive.Root>
      </div>
      {testDialogs.map(({ id, component: Dialog }) => (
        <Dialog
          key={id}
          packId={packId}
          pack={pack}
          open={dialog === id}
          onOpenChange={(open) => {
            setDialog(open ? id : null);
          }}
        />
      ))}
      {other ? (
        <ConfirmDialog
          open={otherOpen}
          onOpenChange={setOtherOpen}
          destructive={false}
          title={t('outroJogo.titulo', { pack: other.packName })}
          description={t('outroJogo.texto', { pack: other.packName })}
          confirmLabel={t('outroJogo.irParaTeste')}
          cancelLabel={t('outroJogo.cancelar')}
          onConfirm={() => {
            openTest(other.packId, undefined, other.state === 'bisecting');
          }}
        />
      ) : null}
    </>
  );
}

interface TestMenuProps extends Pick<HeaderSlotProps, 'packId' | 'pack'> {
  openTest: (sessionId?: string) => void;
  openDialog: (id: string) => void;
}

/** O conteúdo do ▾, montado só com o menu aberto (lê as sessões e a instância na hora). */
function TestMenu({ packId, pack, openTest, openDialog }: TestMenuProps) {
  const { t } = useTranslation('teste');
  const game = useGame();
  const sessions = useTestSessions(packId);
  const settings = useTestSettings(packId);
  const reveal = useRevealInstance(packId, {
    onError: (error) => {
      showToast({ kind: 'danger', title: appErrorMessage(toAppError(error)) });
    },
  });
  const context: TestMenuContext = {
    packId,
    pack,
    game,
    lastSession: sessions.data?.[0] ?? null,
    instanceExists: settings.data?.instanceExists ?? false,
    openTest,
    openDialog,
    revealInstance: () => {
      reveal.mutate();
    },
  };
  const groups = TEST_MENU_GROUPS.map((group) => ({
    ...group,
    items: itemsOf(group.id, testMenuItems),
  })).filter((group) => group.items.length > 0);

  return (
    <MenuContent>
      {groups.map((group, index) => (
        <Fragment key={group.id}>
          {index > 0 ? <MenuSeparator /> : null}
          {group.titleKey ? (
            <MenuPrimitive.Label className="menu__label">
              {t(group.titleKey as 'menu.perfil')}
            </MenuPrimitive.Label>
          ) : null}
          {group.items.map((item) =>
            isMenuBlock(item) ? (
              <item.component key={item.id} context={context} />
            ) : (
              <MenuItem
                key={item.id}
                icon={item.icon}
                description={item.description?.(context) ?? undefined}
                disabled={item.disabled?.(context) ?? false}
                onSelect={() => {
                  item.onSelect(context);
                }}
              >
                {item.label(context)}
              </MenuItem>
            ),
          )}
        </Fragment>
      ))}
    </MenuContent>
  );
}
