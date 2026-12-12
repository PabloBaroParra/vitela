// Below a tool's open action: how the tool works, then the questions people
// ask about it. The same words the tool's static pages carry
// (src/features/seo/pages.ts), so readers and crawlers get one text.

interface ToolAboutProps {
  readonly howTitle: string;
  readonly intro: string;
  readonly faqTitle: string;
  readonly faqs: readonly { readonly question: string; readonly answer: string }[];
}

export function ToolAbout({ howTitle, intro, faqTitle, faqs }: ToolAboutProps) {
  return (
    <div className="tool-about">
      <section className="tool-about__part" aria-labelledby="tool-about-how">
        <h2 id="tool-about-how" className="tool-about__title">
          {howTitle}
        </h2>
        <p className="tool-about__intro">{intro}</p>
      </section>
      <section className="tool-about__part" aria-labelledby="tool-about-faq">
        <h2 id="tool-about-faq" className="tool-about__title">
          {faqTitle}
        </h2>
        {faqs.map(({ question, answer }) => (
          <div key={question} className="tool-about__faq">
            <h3 className="tool-about__question">{question}</h3>
            <p className="tool-about__answer">{answer}</p>
          </div>
        ))}
      </section>
    </div>
  );
}
