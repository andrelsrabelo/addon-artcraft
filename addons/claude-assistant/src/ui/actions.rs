//! Quick actions per app: one-click prompts for text, slides or spreadsheets.

use crate::AppKind;

pub(crate) fn quick_actions(kind: AppKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        AppKind::Word => &[
            ("Resumir", "Leia o documento e escreva aqui um resumo de 5 linhas. Não altere o documento."),
            ("Revisar texto", "Revise ortografia, gramática e clareza do documento. Corrija diretamente no documento e liste o que mudou."),
            ("Melhorar seleção", "Reescreva o trecho selecionado para ficar mais claro e conciso, mantendo o sentido, e substitua no documento."),
            ("Padronizar títulos", "Aplique estilos de título (Título 1, Título 2) aos cabeçalhos do documento de forma consistente."),
            ("Inserir sumário", "Insira um sumário no início do documento com base nos títulos."),
        ],
        AppKind::Deck => &[
            ("Resumir", "Leia a apresentação e escreva aqui um resumo slide a slide. Não altere nada."),
            ("Notas do orador", "Escreva notas do orador para cada slide com base no conteúdo, e coloque-as nas notas de cada slide."),
            ("Slide de conclusão", "Adicione ao final um slide de conclusão com os 3 pontos principais da apresentação."),
            ("Padronizar títulos", "Deixe os títulos de todos os slides curtos, paralelos e no mesmo estilo."),
            ("Revisar texto", "Corrija ortografia e gramática em todos os slides, diretamente na apresentação."),
        ],
        AppKind::Grid => &[
            ("Explicar planilha", "Leia a planilha ativa e explique aqui a estrutura dos dados e as fórmulas principais. Não altere nada."),
            ("Adicionar totais", "Adicione uma linha de totais abaixo dos dados numéricos da planilha ativa, usando fórmulas SOMA."),
            ("Formatar como tabela", "Formate o intervalo de dados da planilha ativa como tabela com cabeçalho."),
            ("Verificar fórmulas", "Procure erros (#DIV/0!, #REF!, #N/D etc.) e fórmulas inconsistentes na planilha ativa, corrija o que for seguro e liste o resto."),
            ("Criar gráfico", "Crie um gráfico adequado para os dados principais da planilha ativa."),
        ],
    }
}
