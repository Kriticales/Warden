/**
 * Uma linha do formulário (protótipo `configs-formulario`; `.cfgform__row` do design system):
 * à esquerda o rótulo do mod (quando o jar tem), a chave real, a descrição, a faixa e o padrão
 * (com "deduzido" quando veio de uma frase do comentário); à direita o controle do tipo.
 *
 * Texto e números são aplicados ao sair do campo ou com Enter; liga/desliga e opções, na hora; cor,
 * quando o seletor fecha (durante o arraste ela é só o rascunho). Número que não serve ou fora da
 * faixa que o arquivo declara fica com o erro no próprio campo e não é aplicado. Enquanto o que está
 * no campo não chegou ao texto do editor, a linha registra um rascunho ([`FieldDraft`]): é por ele
 * que Ctrl+S, sair do arquivo e trocar de modo levam junto o valor que ainda está sendo digitado.
 *
 * Padrões (C-06, `./defaults/`): "padrão: X" com a origem (ou "padrão desconhecido"), a marca
 * "alterado", o erro do valor do arquivo fora da faixa e **Restaurar padrão**.
 */
import { CircleAlert } from 'lucide-react';
import { memo, useEffect, useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Icon } from '../../../components/ui/icon';
import { Button } from '../../../components/ui/button';
import type { ConfigField, FormValue, KeyDifference } from '../../../lib/ipc/bindings';
import { Switch } from '../../settings/components/fields';
import { ChangedMark, DefaultLine, RangeError, RestoreButton } from './defaults/DefaultInfo';
import {
  checkNumber,
  fieldName,
  rangeText,
  sameValue,
  valueFromText,
  valueText,
  type NumberProblem,
} from './model';

/** O que foi digitado num campo e ainda não está no texto do editor. */
export interface FieldDraft {
  /** Aplica o rascunho. `false` se o valor não serve (o erro aparece no campo). */
  submit: () => boolean;
  /** O nome do campo na tela. */
  name: string;
  /** Onde se digita. */
  input: () => HTMLElement | null;
}

export interface FieldRowProps {
  field: ConfigField;
  /** Põe o valor na fila das edições; termina quando ela foi aplicada ao texto. */
  onEdit: (field: ConfigField, value: FormValue) => Promise<void>;
  /** Registra o rascunho do campo; devolve a função que tira o registro. */
  onDraft: (draft: FieldDraft) => () => void;
  /** "Restaurar padrão" desta chave (C-06). */
  onRestore: (field: ConfigField) => void;
  /** A chave está diferente entre o teste local e o pack (SPEC T12; ADR-0067). */
  pack?: PackKey | null;
}

/** Uma chave diferente entre o teste e o pack, vista de um dos lados. */
export interface PackKey {
  difference: KeyDifference;
  /** O lado aberto no editor: no teste mostra "no pack: X" e Trazer; no pack, "no teste: X". */
  side: 'test' | 'pack';
  /** "Trazer para o pack" desta chave (só no teste, com a chave nos dois lados). */
  onBring?: (() => void) | undefined;
  busy?: boolean;
}

/** "no pack: 256" e **Trazer para o pack** (esboço aprovado `design/bug-01/configs.html`). */
function PackLine({ pack }: { pack: PackKey }) {
  const { t } = useTranslation('configs');
  const other = pack.side === 'test' ? pack.difference.pack : pack.difference.test;
  return (
    <div className="cfgform__pack">
      <span className="pk">
        {pack.side === 'test' ? t('chave.noPack') : t('chave.noTeste')}{' '}
        <b>{other ?? t('chave.ausente')}</b>
      </span>
      {pack.side === 'test' && pack.onBring && pack.difference.perKey ? (
        <Button
          size="sm"
          loading={pack.busy ?? false}
          title={t('chave.trazerDica', { valor: pack.difference.test ?? '' })}
          aria-label={t('chave.trazerChave', { chave: pack.difference.key })}
          onClick={pack.onBring}
        >
          {t('chave.trazer')}
        </Button>
      ) : null}
    </div>
  );
}

function Meta({ field, id }: { field: ConfigField; id: string }) {
  const { t } = useTranslation('configsFormulario');
  const range = field.range ? rangeText(field.range) : null;
  return (
    <>
      {field.label ? (
        <div
          className="cfgform__label"
          title={t('campo.rotuloDica', {
            idioma: t(field.label.locale === 'ptBr' ? 'campo.idioma_ptBr' : 'campo.idioma_enUs'),
          })}
        >
          {field.label.text} <ChangedMark field={field} />
        </div>
      ) : null}
      <div className="cfgform__key">
        {field.key}
        {field.label ? null : <ChangedMark field={field} />}
      </div>
      <div className="cfgform__desc" id={`${id}-desc`}>
        {field.label?.tooltip ? <p>{field.label.tooltip}</p> : null}
        {field.description ? <p className="cfgform__comment">{field.description}</p> : null}
        {range ? (
          <p>
            {range.kind === 'both'
              ? t('campo.faixa', { min: range.min, max: range.max })
              : range.kind === 'min'
                ? t('campo.faixaMin', { min: range.min })
                : range.kind === 'max'
                  ? t('campo.faixaMax', { max: range.max })
                  : t('campo.faixaTexto', { texto: range.text })}
            {field.range?.inferred ? (
              <>
                {' '}
                <span className="tag tag--plain" title={t('campo.deduzidoDica')}>
                  {t('campo.deduzido')}
                </span>
              </>
            ) : null}
          </p>
        ) : null}
      </div>
      <DefaultLine field={field} />
    </>
  );
}

/** Memorizada: num arquivo grande, só a linha que mudou é refeita. */
export const FieldRow = memo(function FieldRow({
  field,
  onEdit,
  onDraft,
  onRestore,
  pack = null,
}: FieldRowProps) {
  const { t } = useTranslation('configsFormulario');
  const id = useId();
  const name = fieldName(field);
  const current = valueText(field.value);
  const [draft, setDraft] = useState(current);
  const [problem, setProblem] = useState<NumberProblem | null>(null);
  // O último texto enviado daqui, e se ele já está no texto do editor.
  const [sent, setSent] = useState<{ text: string; applied: boolean } | null>(null);
  // O valor do arquivo mudou (aplicado, desfeito ou relido): o rascunho acompanha, a não ser que
  // a pessoa tenha continuado a digitar enquanto a edição daqui era aplicada.
  const [seen, setSeen] = useState(current);
  if (seen !== current) {
    setSeen(current);
    if (sent === null || sent.text === draft) setDraft(current);
    setSent(null);
    setProblem(null);
  }

  const submit = (text: string): boolean => {
    // Sair do campo sem mudar nada não regrava (uma lista com `""` viraria lista vazia).
    if (text === current) {
      setProblem(null);
      return true;
    }
    if (text === sent?.text) return true;
    const control = field.control;
    if (control.type === 'number') {
      const found = checkNumber(text, control.integer, field.range);
      setProblem(found);
      if (found) return false;
    }
    const value = valueFromText(field, text);
    if (!sameValue(value, field.value)) {
      setSent({ text, applied: false });
      void onEdit(field, value).then(() => {
        setSent((last) => (last?.text === text ? { text, applied: true } : last));
      });
    }
    return true;
  };

  /** Liga/desliga, opções e a cor escolhida: o valor já vale, e o rascunho é ele, não o anterior. */
  const choose = (text: string) => {
    setDraft(text);
    submit(text);
  };

  const waiting =
    draft !== current &&
    !(sent?.applied && sent.text === draft) &&
    !sameValue(valueFromText(field, draft), field.value);
  const row = useRef<HTMLDivElement>(null);
  const latest = useRef(() => submit(draft));
  useEffect(() => {
    latest.current = () => submit(draft);
  });
  useEffect(() => {
    if (!waiting) return undefined;
    return onDraft({
      submit: () => latest.current(),
      name,
      input: () => row.current?.querySelector<HTMLElement>('input[type="text"], textarea') ?? null,
    });
  }, [waiting, onDraft, name]);

  const errorId = `${id}-err`;
  const rangeId = `${id}-range`;
  // O valor que já está no arquivo fora da faixa (C-06); o erro do que se digita vale mais.
  const fileError = problem === null && field.outOfRange;
  const described = [problem ? errorId : '', fileError ? rangeId : '', `${id}-desc`]
    .filter(Boolean)
    .join(' ');
  const control = field.control;
  let input;
  switch (control.type) {
    case 'toggle': {
      const checked = current === 'true';
      input = (
        <Switch
          label={<span className="sr-only">{name}</span>}
          checked={checked}
          onText={t('campo.ligado')}
          offText={t('campo.desligado')}
          onChange={(next) => {
            choose(String(next));
          }}
        />
      );
      break;
    }
    case 'options':
      input = (
        <select
          className="select select--sm"
          aria-label={name}
          aria-describedby={described}
          value={current}
          onChange={(event) => {
            choose(event.target.value);
          }}
        >
          {control.values.includes(current) ? null : <option value={current}>{current}</option>}
          {control.values.map((value) => (
            <option key={value} value={value}>
              {value}
            </option>
          ))}
        </select>
      );
      break;
    case 'list':
      input = (
        <textarea
          className="textarea input--sm t-mono"
          aria-label={name}
          aria-describedby={`${described} ${id}-list`}
          rows={Math.min(Math.max(draft.split('\n').length, 2), 8)}
          value={draft}
          onChange={(event) => {
            setDraft(event.target.value);
          }}
          onBlur={() => {
            submit(draft);
          }}
        />
      );
      break;
    case 'color': {
      // Mantém maiúsculas ou minúsculas como o arquivo escreve.
      const upper = current !== current.toLowerCase();
      const asWritten = (color: string) => (upper ? color.toUpperCase() : color);
      input = (
        <span className="row cfgform__color">
          <ColorInput
            label={t('campo.cor', { campo: name })}
            // Uma cor pela metade no texto ao lado não serve para o seletor.
            value={HEX_COLOR.test(draft) ? draft : current}
            onDraft={(color) => {
              setDraft(asWritten(color));
            }}
            onChoose={(color) => {
              choose(asWritten(color));
            }}
            onLeave={() => {
              submit(draft);
            }}
          />
          <TextInput
            name={name}
            described={described}
            draft={draft}
            invalid={false}
            onDraft={setDraft}
            onSubmit={submit}
          />
        </span>
      );
      break;
    }
    case 'number':
    case 'text':
      input = (
        <TextInput
          name={name}
          described={described}
          draft={draft}
          invalid={problem !== null || fileError}
          numeric={control.type === 'number'}
          onDraft={setDraft}
          onSubmit={submit}
        />
      );
      break;
  }

  return (
    <div
      ref={row}
      data-key={field.key}
      data-line={field.line}
      className={[
        'cfgform__row',
        field.defaultState === 'changed' ? 'cfgform__row--changed' : '',
        problem || fileError ? 'cfgform__row--error' : '',
        pack ? 'cfgform__row--diff' : '',
      ]
        .filter(Boolean)
        .join(' ')}
    >
      <div className="cfgform__info">
        <Meta field={field} id={id} />
        {control.type === 'list' ? (
          <div className="cfgform__desc" id={`${id}-list`}>
            {t('campo.lista')}
          </div>
        ) : null}
        {problem ? (
          <div className="field__error" id={errorId} role="alert">
            <Icon icon={CircleAlert} size="sm" />
            <span>
              {problem === 'foraDaFaixa'
                ? t('campo.foraDaFaixa', { valor: draft.trim() })
                : t(`campo.${problem}`)}
            </span>
          </div>
        ) : fileError ? (
          <RangeError field={field} id={rangeId} />
        ) : null}
        {pack ? <PackLine pack={pack} /> : null}
      </div>
      <div className="cfgform__ctl">{input}</div>
      <div className="cfgform__act">
        <RestoreButton field={field} onRestore={onRestore} />
      </div>
    </div>
  );
});

/** O que o `<input type="color">` aceita. */
const HEX_COLOR = /^#[0-9a-f]{6}$/i;

interface ColorInputProps {
  label: string;
  value: string;
  /** Cada cor por que o arraste passa. */
  onDraft: (color: string) => void;
  /** A cor com que o seletor fechou. */
  onChoose: (color: string) => void;
  /** O foco saiu: garante a cor se o seletor fechou sem avisar. */
  onLeave: () => void;
}

/**
 * O seletor de cor. O `onChange` do React é o evento `input`, que vem a cada movimento do arraste;
 * o fim da escolha é o `change` nativo, ouvido aqui.
 */
function ColorInput({ label, value, onDraft, onChoose, onLeave }: ColorInputProps) {
  const picker = useRef<HTMLInputElement>(null);
  const latest = useRef(onChoose);
  useEffect(() => {
    latest.current = onChoose;
  });
  useEffect(() => {
    const input = picker.current;
    if (!input) return undefined;
    const choose = () => {
      latest.current(input.value);
    };
    input.addEventListener('change', choose);
    return () => {
      input.removeEventListener('change', choose);
    };
  }, []);
  return (
    <input
      ref={picker}
      type="color"
      aria-label={label}
      value={value.toLowerCase()}
      onChange={(event) => {
        onDraft(event.target.value);
      }}
      onBlur={onLeave}
    />
  );
}

interface TextInputProps {
  name: string;
  described: string;
  draft: string;
  invalid: boolean;
  numeric?: boolean;
  onDraft: (text: string) => void;
  onSubmit: (text: string) => void;
}

function TextInput({
  name,
  described,
  draft,
  invalid,
  numeric = false,
  onDraft,
  onSubmit,
}: TextInputProps) {
  return (
    <input
      className="input input--sm"
      type="text"
      inputMode={numeric ? 'decimal' : undefined}
      aria-label={name}
      aria-describedby={described}
      aria-invalid={invalid ? true : undefined}
      value={draft}
      onChange={(event) => {
        onDraft(event.target.value);
      }}
      onBlur={() => {
        onSubmit(draft);
      }}
      onKeyDown={(event) => {
        if (event.key === 'Enter') {
          event.preventDefault();
          onSubmit(draft);
        }
      }}
    />
  );
}
