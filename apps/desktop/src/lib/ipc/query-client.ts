/**
 * Cliente do TanStack Query do app, com uma garantia a mais (ADR-0150): invalidação que chega
 * durante a primeira leitura de uma consulta não se perde.
 *
 * Na biblioteca, invalidar uma consulta que está sendo lida só começa outra leitura se já houver
 * um dado. Sem dado, ela aproveita a leitura em andamento, que pode trazer o estado de antes da
 * mudança; e, quando essa leitura termina, a marca de inválida é apagada. A tela ficaria com o
 * dado velho até a invalidação seguinte, que pode não vir.
 */
import {
  QueryClient,
  type InvalidateOptions,
  type InvalidateQueryFilters,
  type Query,
  type QueryKey,
} from '@tanstack/react-query';

export class WardenQueryClient extends QueryClient {
  /**
   * Igual à da biblioteca, e repete a invalidação das consultas em primeira leitura assim que ela
   * termina. A promessa inclui a releitura das que estão na tela.
   */
  override async invalidateQueries<TTaggedQueryKey extends QueryKey = QueryKey>(
    filters?: InvalidateQueryFilters<TTaggedQueryKey>,
    options?: InvalidateOptions,
  ): Promise<void> {
    // Anotadas antes de invalidar: uma leitura que começa por causa desta chamada já é nova. Uma
    // leitura em pausa (`paused`) também fica fora: ao continuar, ela lê de novo do começo.
    const firstReads = this.getQueryCache()
      .findAll(filters)
      .filter((query) => query.state.fetchStatus === 'fetching' && query.state.data === undefined);
    const refetchType = filters?.refetchType ?? filters?.type ?? 'active';
    const waits = [super.invalidateQueries(filters, options)];
    for (const query of firstReads) {
      const repeated = this.#invalidateAfterRead(query, refetchType, options);
      // Como na biblioteca, só se espera a consulta que vai ser relida: sem tela, fica a marca.
      if (query.isActive() && (refetchType === 'active' || refetchType === 'all')) {
        waits.push(repeated);
      }
    }
    await Promise.all(waits);
  }

  /** Espera a leitura em andamento e invalida a consulta de novo, se ninguém a releu antes. */
  async #invalidateAfterRead(
    query: Query,
    refetchType: NonNullable<InvalidateQueryFilters['refetchType']>,
    options?: InvalidateOptions,
  ): Promise<void> {
    await settled(query);
    if (query.state.fetchStatus !== 'idle') {
      // Outra leitura já começou, depois da mudança (por exemplo, a de outro aviso que chegou
      // durante a mesma primeira leitura): ela traz o dado novo.
      await settled(query);
      return;
    }
    await super.invalidateQueries({ queryKey: query.queryKey, exact: true, refetchType }, options);
  }
}

/** Espera a leitura em andamento terminar, bem ou mal: o erro dela fica no estado da consulta. */
async function settled(query: Query): Promise<void> {
  await query.promise?.catch(() => undefined);
}
