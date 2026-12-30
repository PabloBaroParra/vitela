// Dispatches one request from the UI to the engine and shapes the reply.
// Pure apart from the engine it is given, so it is tested with a fake one.

import { errorKind, errorMessage, errorReason } from '../core/errors.js';
import type { EngineResults, RequestEnvelope, WorkerMessage } from '../core/protocol.js';
import type { Engine } from '../core/types.js';

export interface Reply {
  readonly message: WorkerMessage;
  readonly transfer: Transferable[];
}

export async function handleRequest(engine: Engine, { id, request }: RequestEnvelope): Promise<Reply> {
  try {
    switch (request.kind) {
      case 'open':
        return {
          message: { type: 'result', id, value: await engine.open(request.bytes, request.password) },
          transfer: [],
        };
      case 'renderPage': {
        const page = await engine.renderPage(request.document, request.pageIndex, request.dpi, request.options);
        return { message: { type: 'result', id, value: page }, transfer: [page.rgba.buffer as ArrayBuffer] };
      }
      case 'close':
        await engine.close(request.document);
        return { message: { type: 'result', id, value: undefined }, transfer: [] };
      case 'save': {
        const bytes = await engine.saveToBytes(request.document, request.invalidateSignatures);
        // A whole PDF: handed over, not copied.
        return { message: { type: 'result', id, value: bytes }, transfer: [bytes.buffer as ArrayBuffer] };
      }
      case 'holdsEncryptedContent':
        return result(id, await engine.holdsEncryptedContent(request.document));
      // An edit's answer is the document's page list: small, copied.
      case 'applyEdit':
        return result(id, await engine.applyEdit(request.document, request.edit));
      case 'undo':
        return result(id, await engine.undo(request.document));
      case 'redo':
        return result(id, await engine.redo(request.document));
      case 'prepareImport':
        return result(id, await engine.prepareImport(request.bytes, request.password));
      case 'discardImport':
        await engine.discardImport(request.id);
        return result(id, undefined);
      case 'importPrepared':
        return result(id, await engine.importPrepared(request.document, request.ids, request.index));
      case 'duplicatePages':
        return result(id, await engine.duplicatePages(request.document, request.from, request.count));
      // Text replies are small (a few rects per line or match): copied, not
      // transferred.
      case 'search':
        return result(id, await engine.search(request.document, request.query, request.options));
      case 'selectText': {
        const { document, pageIndex, anchor, focus } = request;
        return result(id, await engine.selectText(document, pageIndex, anchor, focus));
      }
      case 'selectWord':
        return result(id, await engine.selectWord(request.document, request.pageIndex, request.point));
      // Annotation replies are a few numbers per annotation: copied.
      case 'annotations':
        return result(id, await engine.annotations(request.document));
      case 'comments':
        return result(id, await engine.comments(request.document));
      case 'commentThreads':
        return result(id, await engine.commentThreads(request.document));
      // Form fields too: a name, a box and a value each.
      case 'formFields':
        return result(id, await engine.formFields(request.document));
      case 'freeTextLayout':
        return result(id, await engine.freeTextLayout(request.contents, request.widthPt, request.heightPt, request.style));
      case 'stampPlacement': {
        const { document, pageIndex, image, anchor } = request;
        return result(id, await engine.stampPlacement(document, pageIndex, image, anchor));
      }
      // The compress questions are a list of names, a refusal and a yes/no: copied.
      case 'compressPresets':
        return result(id, await engine.compressPresets());
      case 'compressionRefusal':
        return result(id, await engine.compressionRefusal(request.document));
      case 'compressionInvalidatesSignatures':
        return result(id, await engine.compressionInvalidatesSignatures(request.document));
      case 'saveCompressed': {
        const { document, preset, invalidateSignatures } = request;
        const compressed = await engine.saveCompressedToBytes(document, preset, invalidateSignatures);
        // The report is small; the PDF in it is handed over, not copied.
        return {
          message: { type: 'result', id, value: compressed },
          transfer: [compressed.bytes.buffer as ArrayBuffer],
        };
      }
      // The properties are a few strings, the gate a sentence: copied.
      case 'documentProperties':
        return result(id, await engine.documentProperties(request.document));
      case 'metadataRefusal':
        return result(id, await engine.metadataRefusal(request.document));
      // The page-content model is plain values (items, blocks, a style, a few
      // names, a sentence, a number): copied.
      case 'contentEditingRefusal':
        return result(id, await engine.contentEditingRefusal(request.document));
      case 'formFieldEditingRefusal':
        return result(id, await engine.formFieldEditingRefusal(request.document));
      case 'readPageContent':
        return result(id, await engine.readPageContent(request.document, request.pageIndex));
      case 'readTextBlocks':
        return result(id, await engine.readTextBlocks(request.document, request.pageIndex));
      case 'readParagraphBlocks':
        return result(id, await engine.readParagraphBlocks(request.document, request.pageIndex));
      case 'textRunStyle': {
        const { document, pageIndex, runId } = request;
        return result(id, await engine.textRunStyle(document, pageIndex, runId));
      }
      case 'pageFontFamilies':
        return result(id, await engine.pageFontFamilies(request.document, request.pageIndex));
      case 'contentBaseGeneration':
        return result(id, await engine.contentBaseGeneration(request.document));
      // A run's look is a few flags, copied; its font program is bytes the
      // UI hands to a FontFace: transferred.
      case 'textRunLook': {
        const { document, pageIndex, runId } = request;
        return result(id, await engine.textRunLook(document, pageIndex, runId));
      }
      case 'textOffer':
        return result(id, await engine.textOffer(request.document, request.pageIndex, request.runIds));
      case 'copyTextFormat':
        return result(id, await engine.copyTextFormat(request.document, request.pageIndex, request.runIds));
      case 'restackOffer':
        return result(id, await engine.restackOffer(request.document, request.pageIndex, request.members));
      case 'transformOffer':
        return result(id, await engine.transformOffer(request.document, request.pageIndex, request.members));
      case 'cropOffer':
        return result(id, await engine.cropOffer(request.document, request.pageIndex, request.imageId));
      case 'renderUncropped': {
        const page = await engine.renderUncropped(request.document, request.pageIndex, request.imageId, request.dpi, request.options);
        return { message: { type: 'result', id, value: page }, transfer: [page.rgba.buffer as ArrayBuffer] };
      }
      case 'textRunFontProgram': {
        const { document, pageIndex, runId } = request;
        const program = await engine.textRunFontProgram(document, pageIndex, runId);
        return { message: { type: 'result', id, value: program }, transfer: program ? [program.bytes.buffer as ArrayBuffer] : [] };
      }
      // The answer is a yes, or a refusal like any other: nothing to copy.
      case 'checkImageReplacement': {
        const { document, pageIndex, imageId } = request;
        return result(id, await engine.checkImageReplacement(document, pageIndex, imageId));
      }
      // The clip's PDF moves to the page, which holds on to it.
      case 'copyContentSelection': {
        const { document, pageIndex, members, forCut } = request;
        const clip = await engine.copyContentSelection(document, pageIndex, members, forCut);
        return { message: { type: 'result', id, value: clip }, transfer: [clip.pdf.buffer as ArrayBuffer] };
      }
      // The looks are a few numbers, the gate a sentence: copied.
      case 'watermarkDefaults':
        return result(id, await engine.watermarkDefaults());
      case 'watermarkRefusal':
        return result(id, await engine.watermarkRefusal(request.document));
      // The protect questions are a sentence and a yes/no: copied.
      case 'protectionRefusal':
        return result(id, await engine.protectionRefusal(request.document));
      case 'protectionInvalidatesSignatures':
        return result(id, await engine.protectionInvalidatesSignatures(request.document));
      case 'protect': {
        const { document, openPassword, permissionsPassword, invalidateSignatures } = request;
        const bytes = await engine.protectToBytes(document, { openPassword, permissionsPassword }, invalidateSignatures);
        // A whole PDF: handed over, not copied.
        return { message: { type: 'result', id, value: bytes }, transfer: [bytes.buffer as ArrayBuffer] };
      }
      // Removing the password: two questions, then the plain copy, transferred.
      // The permissions password goes to the core and is never echoed.
      case 'unprotectionNeedsPermissionsPassword':
        return result(id, await engine.unprotectionNeedsPermissionsPassword(request.document));
      case 'unprotectionInvalidatesSignatures':
        return result(id, await engine.unprotectionInvalidatesSignatures(request.document));
      case 'unprotect': {
        const bytes = await engine.unprotectToBytes(
          request.document,
          request.permissionsPassword,
          request.invalidateSignatures,
        );
        return { message: { type: 'result', id, value: bytes }, transfer: [bytes.buffer as ArrayBuffer] };
      }
      // Signing: the certificate stays in the engine; only its id and its
      // identities' names come back, copied. The password is never echoed.
      case 'openSigningCertificate':
        return result(id, await engine.openSigningCertificate(request.bytes, request.password));
      case 'closeSigningCertificate':
        return result(id, await engine.closeSigningCertificate(request.id));
      // A document's signatures, checked against the trust list the page
      // keeps: plain values, copied.
      case 'readSignatures':
        return result(id, await engine.readSignatures(request.document, request.trusted));
      case 'describeCertificate':
        return result(id, await engine.describeCertificate(request.der));
      case 'signingRefusal':
        return result(id, await engine.signingRefusal(request.document));
      case 'sign': {
        const { document, certificate, identityId, placement } = request;
        const bytes = await engine.signToBytes(document, certificate, identityId, placement);
        // A whole PDF: handed over, not copied.
        return { message: { type: 'result', id, value: bytes }, transfer: [bytes.buffer as ArrayBuffer] };
      }
      // The image-export questions are lists of numbers and names: copied.
      case 'imageExportFormats':
        return result(id, await engine.imageExportFormats());
      case 'parsePageSelection':
        return result(id, await engine.parsePageSelection(request.input, request.totalPages));
      case 'pageImageFileNames': {
        const { documentName, pages, totalPages, format } = request;
        return result(id, await engine.pageImageFileNames(documentName, pages, totalPages, format));
      }
      case 'firstPageTooLargeToExport':
        return result(id, await engine.firstPageTooLargeToExport(request.document, request.pages, request.dpi));
      case 'openImageExport':
        return result(id, await engine.openImageExport(request.document));
      case 'exportPageImage': {
        const { pageIndex, dpi, format } = request;
        const image = await engine.exportPageImage(request.export, pageIndex, dpi, format);
        // A whole image file: handed over, not copied.
        return { message: { type: 'result', id, value: image }, transfer: [image.buffer as ArrayBuffer] };
      }
      case 'closeImageExport':
        return result(id, await engine.closeImageExport(request.export));
      case 'openPrintSnapshot':
        return result(id, await engine.openPrintSnapshot(request.document));
      // The extract questions and a split plan are a sentence, a yes/no and a few parts: copied.
      case 'extractionRefusal':
        return result(id, await engine.extractionRefusal(request.document));
      case 'extractSourceIsSigned':
        return result(id, await engine.extractSourceIsSigned(request.document));
      case 'planSplit': {
        const { cuts, totalPages, documentName } = request;
        return result(id, await engine.planSplit(cuts, totalPages, documentName));
      }
      case 'imagesToPdf': {
        const { images, pageSize, margin } = request;
        const outcome = await engine.imagesToPdf(images, { pageSize, margin });
        // A whole PDF: handed over, not copied. A refusal is a few words.
        return {
          message: { type: 'result', id, value: outcome },
          transfer: outcome.kind === 'created' ? [outcome.bytes.buffer as ArrayBuffer] : [],
        };
      }
      case 'extract': {
        const bytes = await engine.extractPages(request.document, request.pages);
        // A whole PDF: handed over, not copied.
        return { message: { type: 'result', id, value: bytes }, transfer: [bytes.buffer as ArrayBuffer] };
      }
      case 'flattenRefusal':
        return result(id, await engine.flattenRefusal(request.document));
      case 'flatten': {
        const copy = await engine.flattenToBytes(request.document);
        // A whole PDF: handed over, not copied.
        return { message: { type: 'result', id, value: copy }, transfer: [copy.bytes.buffer as ArrayBuffer] };
      }
    }
  } catch (error) {
    // The core names every failure kind (`WrongPassword`, ...): the UI
    // branches on that name, so it must cross the worker boundary too.
    const reason = errorReason(error);
    const failure = { type: 'error', id, name: errorKind(error) ?? 'Error', message: errorMessage(error) } as const;
    return { message: reason === null ? failure : { ...failure, reason }, transfer: [] };
  }
}

function result(id: number, value: EngineResults[keyof EngineResults]): Reply {
  return { message: { type: 'result', id, value }, transfer: [] };
}
