/**
 * Sensor Sculk, a seção de IA do pack (SPEC T14; ESTRUTURA §13; protótipo aprovado
 * `design/bug-01/sensor-sculk.html`, versão 2 "Clássico de desktop"; ADR-0064; layout da
 * ADR-0180): o cabeçalho da tela com **Nova conversa** e, embaixo, a coluna de conversas à
 * esquerda, a conversa (ou Nova conversa) no meio e a gaveta **Detalhes** recolhível à direita,
 * usando a área inteira ao lado do menu do pack.
 *
 * Sem a chave do provedor ativo (D-18: Gemini, OpenAI ou Claude), o meio mostra o caminho para
 * Configurações, citando os três provedores, com o Gemini sugerido; as conversas continuam na
 * lista, e cada uma continua no provedor em que começou.
 */
import type { UseQueryResult } from '@tanstack/react-query';
import { Link, useNavigate } from '@tanstack/react-router';
import { KeyRound, PanelRight, Plus } from 'lucide-react';
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import { useTranslation } from 'react-i18next';

import { INNER_TITLE, PAGE_TITLE_ATTRIBUTE } from '../../../app/layout/focus';
import { PageHead } from '../../../app/layout/PageHead';
import { EmptyState } from '../../../components/common/EmptyState';
import { ErrorPanel } from '../../../components/common/ErrorPanel';
import { LoadingState } from '../../../components/common/LoadingState';
import { Alert } from '../../../components/ui/alert';
import { Button, buttonVariants } from '../../../components/ui/button';
import { Icon } from '../../../components/ui/icon';
import { showToast } from '../../../components/ui/toast';
import type {
  AiConversationSummary,
  AiConversationView,
  AiProvider,
  AiSymptom,
  PackId,
  SearchMode,
} from '../../../lib/ipc/bindings';
import { providerName } from '../../settings/ai/providers';
import { KEYS_PAGE } from '../../settings/pages';
import { useSecretsStatus } from '../../settings/api';
import { formatWhen } from '../../test/text';
import {
  useAiConversation,
  useAiConversations,
  useAiLiveUpdates,
  useAiSettings,
  useDeleteConversation,
  useRetryConversation,
  useSendQuestion,
} from './api';
import { Composer } from './Composer';
import { ConversationList, conversationTitle } from './ConversationList';
import { DetailsDrawer, DRAWER_ID } from './DetailsDrawer';
import { NewConversation } from './NewConversation';
import { lastMode, noticesOf } from './status';
import { answerDomId, questionDomId, scrollTo, Thread } from './Thread';
import './sculk.css';

export function SculkPage({
  packId,
  conversationId,
  sessionId,
  subject = null,
  symptom = null,
}: {
  packId: PackId;
  conversationId: string | null;
  sessionId: string | null;
  /** O assunto vindo de "✦ Perguntar ao Sculk" em Problemas (só na conversa nova). */
  subject?: string | null;
  symptom?: AiSymptom | null;
}) {
  const { t } = useTranslation('ia');
  const { t: te } = useTranslation('editor');
  const navigate = useNavigate();
  const secrets = useSecretsStatus();
  const settings = useAiSettings();
  const list = useAiConversations(packId);
  const [drawer, setDrawer] = useState(false);
  useAiLiveUpdates(packId);
  // Sem conversa aberta não há o que detalhar: a gaveta fecha, por onde quer que se tenha saído
  // (Nova conversa, o menu do pack, o histórico). Se ficasse aberta, voltaria sozinha na conversa
  // seguinte e, na janela estreita, esconderia a lista.
  if (conversationId === null && drawer) setDrawer(false);

  const goNew = () => {
    void navigate({ to: '/packs/$packId/ia', params: { packId } });
  };
  const goTo = (id: string) => {
    void navigate({ to: '/packs/$packId/ia/$conversaId', params: { packId, conversaId: id } });
  };

  const provider = settings.data?.provider ?? null;
  const keyConfigured = provider !== null && (secrets.data?.[provider] ?? false);

  let main: ReactNode;
  if (secrets.isPending || settings.isPending) {
    main = <LoadingState label={t('secao.carregando')} />;
  } else if (secrets.isError || settings.isError) {
    main = (
      <ErrorPanel
        error={secrets.error ?? settings.error}
        onRetry={() => {
          void secrets.refetch();
          void settings.refetch();
        }}
      />
    );
  } else if (conversationId) {
    main = (
      <ConversationColumn
        key={conversationId}
        packId={packId}
        conversationId={conversationId}
        listed={list.data?.find((item) => item.id === conversationId)}
        drawer={drawer}
        onDrawer={setDrawer}
        onNew={goNew}
        onDeleted={() => {
          const rest = (list.data ?? []).filter((item) => item.id !== conversationId);
          const next = rest[0];
          if (next) goTo(next.id);
          else goNew();
        }}
      />
    );
  } else {
    main = (
      <NewColumn
        key={`${sessionId ?? ''}|${subject ?? ''}|${symptom ?? ''}`}
        packId={packId}
        sessionId={sessionId}
        subject={subject}
        symptom={symptom}
        provider={settings.data.provider}
        keyConfigured={keyConfigured}
        onStarted={goTo}
      />
    );
  }

  return (
    <div className="sculk" data-testid="sensor-sculk">
      <SculkHead title={te('secoes.ia.nome')} sub={te('secoes.ia.desc')} onNew={goNew} />
      <div className="sculk__cols">
        <ConversationList
          conversations={list}
          selectedId={conversationId}
          renderLink={(id, props) => (
            <Link
              to="/packs/$packId/ia/$conversaId"
              params={{ packId, conversaId: id }}
              {...props}
            />
          )}
          provider={provider}
          keyConfigured={keyConfigured}
        />
        {main}
      </div>
    </div>
  );
}

/** O cabeçalho da tela (na seção do pack e em "Analisar um log"), com Nova conversa à direita. */
export function SculkHead({
  title,
  sub,
  onNew,
}: {
  title: string;
  sub: string;
  onNew: () => void;
}) {
  const { t } = useTranslation('ia');
  return (
    <PageHead
      title={title}
      sub={sub}
      actions={
        <Button icon={Plus} onClick={onNew}>
          {t('lista.nova')}
        </Button>
      }
    />
  );
}

/**
 * O topo da coluna do meio: o título e o que vier ao lado. Ao trocar de conversa, o foco vai para
 * este título, e não para o da tela, que não muda.
 */
export function ChatHead({
  title,
  headingRef,
  children,
}: {
  title: string;
  headingRef?: Ref<HTMLHeadingElement>;
  children?: ReactNode;
}) {
  return (
    <div className="colhead">
      <h2
        ref={headingRef}
        className="sculk__title"
        title={title}
        tabIndex={-1}
        {...{ [PAGE_TITLE_ATTRIBUTE]: INNER_TITLE }}
      >
        {title}
      </h2>
      {children}
    </div>
  );
}

function NewColumn({
  packId,
  sessionId,
  subject,
  symptom,
  provider,
  keyConfigured,
  onStarted,
}: {
  packId: PackId;
  sessionId: string | null;
  subject: string | null;
  symptom: AiSymptom | null;
  provider: AiProvider;
  keyConfigured: boolean;
  onStarted: (id: string) => void;
}) {
  const { t } = useTranslation('ia');
  return (
    <section className="sculk__chat" aria-label={t('nova.titulo')}>
      <ChatHead title={t('nova.titulo')} />
      <div className="sculk__scroll">
        {keyConfigured ? (
          <NewConversation
            packId={packId}
            sessionId={sessionId}
            subject={subject}
            initialSymptom={symptom}
            provider={provider}
            onStarted={onStarted}
          />
        ) : (
          <div className="newconv">
            <EmptyState
              glyph="dots"
              title={t(`chave.titulo.${provider}`)}
              text={
                <>
                  {t('chave.texto')} {t('chave.provedores')}
                </>
              }
              actions={
                <Link
                  to="/configuracoes/$pagina"
                  params={{ pagina: KEYS_PAGE }}
                  search={{ chave: provider }}
                  className={buttonVariants({ variant: 'primary' })}
                >
                  <Icon icon={KeyRound} />
                  <span>{t('chave.abrir')}</span>
                </Link>
              }
            />
          </div>
        )}
      </div>
    </section>
  );
}

/** O botão Detalhes, com o número de avisos da conversa. */
export function DetailsButton({
  open,
  count,
  onToggle,
}: {
  open: boolean;
  count: number;
  onToggle: () => void;
}) {
  const { t } = useTranslation('ia');
  return (
    <Button
      size="sm"
      icon={PanelRight}
      aria-expanded={open}
      aria-controls={DRAWER_ID}
      aria-label={count > 0 ? t('detalhes.botaoAvisos', { count }) : t('detalhes.botao')}
      onClick={onToggle}
    >
      {t('detalhes.botao')}
      {count > 0 ? (
        <span className="count count--warn" aria-hidden="true">
          {count}
        </span>
      ) : null}
    </Button>
  );
}

/**
 * Sem a chave do provedor da conversa: o pedido dessa chave, com o caminho para Configurações
 * (CA-T14-21; o estado das chaves é o de Configurações, sempre atual).
 */
export function KeyMissing({ provider }: { provider: AiProvider }) {
  const { t } = useTranslation('ia');
  const secrets = useSecretsStatus();
  if (!secrets.data || secrets.data[provider]) {
    return null;
  }
  return (
    <Alert
      kind="warn"
      title={t(`chave.titulo.${provider}`)}
      actions={
        <Button size="sm" icon={KeyRound} asChild>
          <Link
            to="/configuracoes/$pagina"
            params={{ pagina: KEYS_PAGE }}
            search={{ chave: provider }}
          >
            {t('chave.abrir')}
          </Link>
        </Button>
      }
    >
      {t('faltaChave.texto', { provedor: providerName(provider) })}
    </Alert>
  );
}

/** Até esta distância do fim (px), a pessoa está acompanhando a conversa. */
const NEAR_END_PX = 80;

const isNearEnd = (area: HTMLElement): boolean =>
  area.scrollHeight - area.clientHeight - area.scrollTop <= NEAR_END_PX;

/**
 * A conversa acompanha a pergunta e a resposta: ao enviar, rola até a pergunta nova; quando a
 * resposta (ou o erro) chega, rola até o começo dela, mas só se a pessoa estava no fim. Abrir uma
 * conversa não rola. Devolve o que vai na área que rola.
 */
function useFollowConversation(view: AiConversationView | null) {
  const area = useRef<HTMLDivElement>(null);
  /** A pessoa está no fim. Só muda quando ela rola ou abre algo, nunca porque chegou conteúdo. */
  const following = useRef(true);
  const lastTop = useRef(0);
  const seen = useRef<{ id: string; turns: number; settled: boolean } | null>(null);

  const id = view?.summary.id ?? null;
  const turns = view?.turns.length ?? 0;
  const last = view?.turns.at(-1);
  const settled = !!last?.answer || (!!last?.failure && view?.live === null);

  // Antes da pintura: depois dela, o navegador pode mexer na rolagem por conta do conteúdo novo.
  useLayoutEffect(() => {
    if (id === null) return;
    const before = seen.current;
    seen.current = { id, turns, settled };
    if (before?.id !== id) {
      if (area.current) following.current = isNearEnd(area.current);
      return;
    }
    let target: HTMLElement | null = null;
    if (turns > before.turns) {
      following.current = true;
      target = document.getElementById(questionDomId(id, turns - 1));
    } else if (settled && !before.settled && following.current) {
      target = document.getElementById(answerDomId(id, turns - 1));
    }
    if (target) scrollTo(target, 'start');
  }, [id, turns, settled]);

  return {
    ref: area,
    onScroll: () => {
      if (!area.current) return;
      const top = area.current.scrollTop;
      // Descer não tira do fim: a rolagem suave passa pelo meio do caminho.
      following.current = isNearEnd(area.current) || (following.current && top >= lastTop.current);
      lastTop.current = top;
    },
    // Abrir uma consulta para ler empurra o fim para baixo sem rolar.
    onToggleCapture: () => {
      if (area.current) following.current = isNearEnd(area.current);
    },
  };
}

/**
 * O foco que ficou no título da tela vem para o da conversa quando ele só aparece depois da
 * navegação (a lista ainda não tinha o título). Quem já foi para outro lugar fica onde está.
 */
function useClaimFocusFromScreenTitle(hasTitle: boolean) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    // O título da tela é o marcado sem valor; o da conversa é o `INNER_TITLE`.
    if (hasTitle && document.activeElement?.getAttribute(PAGE_TITLE_ATTRIBUTE) === '') {
      heading.current?.focus({ preventScroll: true });
    }
  }, [hasTitle]);
  return heading;
}

/**
 * A conversa aberta: topo, mensagens, campo de pergunta e a gaveta Detalhes. Enquanto é lida, o
 * topo já tem o título que a lista conhece, no mesmo elemento que fica quando ela chega: é nele
 * que o foco está.
 */
export function ChatColumn({
  packId,
  conversation,
  listed,
  drawer,
  onDrawer,
  onNew,
  onRetry,
  send,
  onDelete,
  scope,
  placeholder,
}: {
  packId: PackId | null;
  conversation: UseQueryResult<AiConversationView, unknown>;
  /** O resumo desta conversa na lista, se ela já foi lida. */
  listed: AiConversationSummary | undefined;
  drawer: boolean;
  onDrawer: (open: boolean) => void;
  onNew: () => void;
  onRetry: () => void;
  send: {
    isPending: boolean;
    error: unknown;
    run: (text: string, mode: SearchMode | null) => Promise<unknown>;
  };
  onDelete: () => Promise<void>;
  scope: 'pack' | 'standalone';
  placeholder?: string | undefined;
}) {
  const { t } = useTranslation('ia');
  const view = conversation.isPending || conversation.isError ? null : conversation.data;
  const notices = view ? noticesOf(view, view.provider) : [];
  const last = view?.turns.at(-1);
  const follow = useFollowConversation(view);
  const summary = view?.summary ?? listed;
  const title = conversation.isError
    ? t('conversa.naoAchou')
    : summary
      ? conversationTitle(summary)
      : null;
  const heading = useClaimFocusFromScreenTitle(title !== null);
  return (
    <>
      <section className="sculk__chat" aria-label={title ?? undefined}>
        {title !== null ? (
          <ChatHead title={title} headingRef={heading}>
            {view ? (
              <>
                <span className="sculk__meta">
                  {t('conversa.meta', {
                    provedor: providerName(view.provider),
                    quando: formatWhen(view.summary.createdAtMs),
                  })}
                </span>
                <DetailsButton
                  open={drawer}
                  count={notices.length}
                  onToggle={() => {
                    onDrawer(!drawer);
                  }}
                />
              </>
            ) : null}
          </ChatHead>
        ) : null}
        {view ? (
          <>
            <div className="sculk__scroll" {...follow}>
              <Thread packId={packId} view={view} onRetry={onRetry} />
            </div>
            <div className="composer__key">
              <KeyMissing provider={view.provider} />
            </div>
            <Composer
              key={view.summary.id}
              provider={view.provider}
              reading={view.live !== null}
              waitingAnswer={!last?.answer && view.live === null}
              initialMode={lastMode(view.turns)}
              sending={send.isPending}
              error={send.error}
              onSend={send.run}
              placeholder={placeholder}
            />
          </>
        ) : conversation.isError ? (
          <div className="newconv">
            <ErrorPanel error={conversation.error} />
          </div>
        ) : (
          <LoadingState label={t('conversa.carregando')} />
        )}
      </section>
      {view && drawer ? (
        <DetailsDrawer
          view={view}
          notices={notices}
          scope={scope}
          onClose={() => {
            onDrawer(false);
            requestAnimationFrame(() =>
              document.querySelector<HTMLElement>(`[aria-controls="${DRAWER_ID}"]`)?.focus(),
            );
          }}
          onDelete={onDelete}
          onNew={onNew}
        />
      ) : null}
    </>
  );
}

function ConversationColumn({
  packId,
  conversationId,
  listed,
  drawer,
  onDrawer,
  onNew,
  onDeleted,
}: {
  packId: PackId;
  conversationId: string;
  listed: AiConversationSummary | undefined;
  drawer: boolean;
  onDrawer: (open: boolean) => void;
  onNew: () => void;
  onDeleted: () => void;
}) {
  const { t } = useTranslation('ia');
  const conversation = useAiConversation(packId, conversationId);
  const send = useSendQuestion(packId, conversationId);
  const { retry } = useRetryConversation(packId, conversationId);
  const remove = useDeleteConversation(packId);
  return (
    <ChatColumn
      packId={packId}
      conversation={conversation}
      listed={listed}
      drawer={drawer}
      onDrawer={onDrawer}
      onNew={onNew}
      onRetry={retry}
      send={{
        isPending: send.isPending,
        error: send.isError ? send.error : null,
        run: (text, mode) => send.mutateAsync({ text, mode }),
      }}
      onDelete={async () => {
        await remove.mutateAsync(conversationId);
        onDrawer(false);
        showToast({ kind: 'ok', title: t('apagar.apagada') });
        onDeleted();
      }}
      scope="pack"
    />
  );
}
